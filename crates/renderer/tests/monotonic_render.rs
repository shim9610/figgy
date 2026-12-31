//! Monotonic-x line series (#271): the envelope draw against the full line
//! draw of the same data (M2), the four calls that take the source and move
//! the x-to-pixel mapping (`set_monotonic`, `append_monotonic`,
//! `resize_monotonic`, `fit_layout`), the general calls that would move it
//! and are refused, the settings that need no source, and every interaction
//! (M6), through the public registered-chart calls.
//!
//! The pixel oracle compares a chart drawing the monotonic series with a
//! chart drawing the same samples as an ordinary line through host
//! columns, on one renderer:
//!
//! - **Sparse views** (at most 4 visible samples per pixel column) keep
//!   every sample, so the two images are byte-identical.
//! - **Dense views** draw first, lowest, highest and last per column. Their
//!   painted pixels are the full draw's within one pixel, both ways: the
//!   full draw stacks one antialiased stroke per sample, whose fringes
//!   reach one pixel into the neighbouring columns from wherever the sample
//!   lies in its column, while the envelope draws four.
//! - An envelope built by appends, or slid by whole columns, is
//!   byte-identical to a full call on the same window; slid by part of a
//!   column, it is the full draw's within one pixel.

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::renderer_bgra as renderer;

use renderer::layout::{ChartArea, Rect};
use renderer::{
    ChartId, Color, ExportOptions, ExportSource, FiggyError, MappingChange, MonotonicAppend,
    MonotonicChartId, MonotonicInterleaved, MonotonicSlices, MonotonicSource, MonotonicUpdate,
    RasterImage, Renderer, RowSetSource, SeriesConfig,
};
use renderer::{MonotonicGroupRef, MonotonicRange};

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

/// A deterministic signal: two sines and a little noise.
fn signal(i: usize) -> f64 {
    let t = i as f64 * 1e-3;
    (t * 3.0).sin() + 0.3 * (t * 37.0).sin() + 0.05 * ((i * 2654435761) % 1000) as f64 / 1000.0
}

fn signal_values(range: std::ops::Range<usize>) -> Vec<f64> {
    range.map(signal).collect()
}

/// A chart the tests export at the screen's mapping: a general chart, or a
/// monotonic one with no sources lent.
trait Exported: Copy {
    fn source(self) -> ExportSource<'static>;
}

impl Exported for ChartId {
    fn source(self) -> ExportSource<'static> {
        ExportSource::Registered(self)
    }
}

impl Exported for MonotonicChartId {
    fn source(self) -> ExportSource<'static> {
        ExportSource::Monotonic {
            chart: self,
            monotonic: &[],
        }
    }
}

fn export(r: &mut Renderer, id: impl Exported, scale: f32) -> Result<RasterImage, FiggyError> {
    r.export_rgba(id.source(), ExportOptions::panel(scale))
        .block_on()
}

/// Monotonic chart `id`'s document replaced by `config` through its editor
/// (`MonotonicConfig::assign`): refused when it would move the mapping.
fn edit(
    r: &mut Renderer,
    id: MonotonicChartId,
    config: renderer::Config,
) -> Result<(), FiggyError> {
    r.monotonic_chart(id)?
        .edit_config(|editor| editor.assign(config))?
        .map_err(|kind| FiggyError::InvalidConfig {
            field: "config",
            kind,
        })
}

fn export_with(
    r: &mut Renderer,
    id: MonotonicChartId,
    scale: f32,
    groups: &[MonotonicGroupRef<'_>],
) -> RasterImage {
    r.export_rgba(
        ExportSource::Monotonic {
            chart: id,
            monotonic: groups,
        },
        ExportOptions::panel(scale),
    )
    .block_on()
    .expect("export with sources")
}

/// Whether a pixel is painted at all.
fn painted(img: &RasterImage, x: u32, y: u32) -> bool {
    img.rgba[((y * img.width + x) * 4 + 3) as usize] > 0
}

/// The pixels painted in one image with nothing painted within `r` pixels
/// in the other, both ways.
fn misses(a: &RasterImage, b: &RasterImage, r: u32) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let near = |img: &RasterImage, x: u32, y: u32| {
        (x.saturating_sub(r)..=(x + r).min(img.width - 1)).any(|xx| {
            (y.saturating_sub(r)..=(y + r).min(img.height - 1)).any(|yy| painted(img, xx, yy))
        })
    };
    let mut count = 0;
    for y in 0..a.height {
        for x in 0..a.width {
            if painted(a, x, y) && !near(b, x, y) {
                count += 1;
            }
            if painted(b, x, y) && !near(a, x, y) {
                count += 1;
            }
        }
    }
    count
}

fn differing(a: &RasterImage, b: &RasterImage) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    a.rgba
        .chunks_exact(4)
        .zip(b.rgba.chunks_exact(4))
        .filter(|(pa, pb)| pa != pb)
        .count()
}

/// The two images are byte-identical.
fn assert_identical(a: &RasterImage, b: &RasterImage, what: &str) {
    assert_eq!(differing(a, b), 0, "{what}: pixels differ");
}

/// Every pixel either image paints lies within one pixel of a pixel the
/// other paints.
fn assert_within_one_pixel(a: &RasterImage, b: &RasterImage, what: &str) {
    assert_eq!(
        misses(a, b, 1),
        0,
        "{what}: painted pixels further apart than 1 px"
    );
}

/// A monotonic stroke against the full draw of the same samples (#999).
/// The stroke gives each pixel the coverage of the piece that covers it
/// most, where the full draw blends every piece over it and darkens the
/// pixels where pieces overlap: the two paint the same pixels within one
/// pixel, and the stroke never paints more than the full draw. The one
/// allowance is a sample on the edge of a piece's quad, which the
/// rasteriser's fixed point may count for one draw and not the other (a
/// quarter of the piece's coverage), in a few pixels at most.
/// With `FIGGY_TEST_MONO_REPORT` set, prints how the stroke differs from
/// the full draw (#999): the pixels it paints darker and lighter by size,
/// and each painted pixel further than one pixel from the other image's
/// ink, with both values. With `FIGGY_TEST_MONO_DUMP` set to a folder, also
/// writes both images there as PNG. For runs on GPUs the cloud container
/// does not have; it changes no result.
fn report_stroke_against_full(full: &RasterImage, stroke: &RasterImage, what: &str) {
    if std::env::var_os("FIGGY_TEST_MONO_REPORT").is_none() {
        return;
    }
    let bucket = |e: i32| match e {
        2..=4 => 0,
        5..=16 => 1,
        17..=32 => 2,
        33..=64 => 3,
        _ => 4,
    };
    let (mut darker, mut lighter, mut inked) = ([0usize; 5], [0usize; 5], 0usize);
    for (f, m) in full.rgba.chunks_exact(4).zip(stroke.rgba.chunks_exact(4)) {
        inked += usize::from(f[3] > 0);
        let e = i32::from(m[3]) - i32::from(f[3]);
        if e > 1 {
            darker[bucket(e)] += 1;
        } else if e < -1 {
            lighter[bucket(-e)] += 1;
        }
    }
    eprintln!(
        "MONO_REPORT {what}: painted {inked}; darker by 2-4/5-16/17-32/33-64/65+ levels \
         {darker:?}; lighter {lighter:?}"
    );
    let alpha =
        |img: &RasterImage, x: u32, y: u32| img.rgba[((y * img.width + x) * 4 + 3) as usize];
    let near = |img: &RasterImage, x: u32, y: u32| {
        (x.saturating_sub(1)..=(x + 1).min(img.width - 1)).any(|xx| {
            (y.saturating_sub(1)..=(y + 1).min(img.height - 1)).any(|yy| painted(img, xx, yy))
        })
    };
    let mut shown = 0;
    for y in 0..full.height {
        for x in 0..full.width {
            for (name, a, b) in [("full", full, stroke), ("stroke", stroke, full)] {
                if painted(a, x, y) && !near(b, x, y) && shown < 40 {
                    shown += 1;
                    eprintln!(
                        "MONO_REPORT {what}: only the {name} paints near ({x}, {y}): full {} stroke {}",
                        alpha(full, x, y),
                        alpha(stroke, x, y)
                    );
                }
            }
        }
    }
    if let Some(dir) = std::env::var_os("FIGGY_TEST_MONO_DUMP") {
        let dir = std::path::PathBuf::from(dir);
        let tag: String = what
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        full.save_png(dir.join(format!("{tag}_full.png")))
            .expect("dump full");
        stroke
            .save_png(dir.join(format!("{tag}_stroke.png")))
            .expect("dump stroke");
    }
}

fn assert_stroke_within_full(full: &RasterImage, stroke: &RasterImage, what: &str) {
    report_stroke_against_full(full, stroke, what);
    assert_within_one_pixel(full, stroke, what);
    let mut painted = 0usize;
    let mut darker = 0usize;
    let mut most = 0i32;
    for (f, m) in full.rgba.chunks_exact(4).zip(stroke.rgba.chunks_exact(4)) {
        painted += usize::from(f[3] > 0);
        let excess = i32::from(m[3]) - i32::from(f[3]);
        if excess > 1 {
            darker += 1;
            most = most.max(excess);
        }
    }
    assert!(
        most <= 64,
        "{what}: a pixel {most} levels darker than the full draw"
    );
    assert!(
        darker * 1_000 <= painted,
        "{what}: {darker} of {painted} painted pixels darker than the full draw"
    );
}

/// A renderer with two charts on one config: the monotonic series `m` of
/// group `g` (channel 0), and the same samples as a line through host
/// columns `x` / `y`.
struct Pair {
    r: Renderer,
    monotonic: MonotonicChartId,
    full: ChartId,
}

fn monotonic_series(width: f32) -> SeriesConfig {
    named_monotonic("m", width)
}

/// Another monotonic series of group `g`: envelope columns belong to one
/// series of one chart, so a second chart names its own.
fn named_monotonic(id: &str, width: f32) -> SeriesConfig {
    SeriesConfig::monotonic_line(id, "g", 0)
        .color(BLUE)
        .width(width)
}

fn full_series(width: f32) -> SeriesConfig {
    SeriesConfig::line("full", "x", "y")
        .color(BLUE)
        .width(width)
}

/// Uploads `values` at `start + i × interval` as the host columns of the
/// full draw.
fn upload_full(r: &mut Renderer, values: &[f64], start: f64, interval: f64) {
    let xs: Vec<f64> = (0..values.len())
        .map(|i| start + i as f64 * interval)
        .collect();
    r.upsert_column("x", &xs).expect("x");
    r.upsert_column("y", &values.to_vec()).expect("y");
}

/// The full call of group `g` on chart `id`, `values` at `start + i ×
/// interval`, at the x range the document's x axis has.
fn set(r: &mut Renderer, id: MonotonicChartId, values: &[f64], start: f64, interval: f64) {
    let (min, max) = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .bottom_x
        .data_range();
    set_range(
        r,
        id,
        values,
        start,
        interval,
        MonotonicRange::X { min, max },
    )
    .expect("set_monotonic");
}

/// The full call of group `g` on chart `id` with `range`.
fn set_range(
    r: &mut Renderer,
    id: MonotonicChartId,
    values: &[f64],
    start: f64,
    interval: f64,
    range: MonotonicRange,
) -> Result<MonotonicUpdate, FiggyError> {
    let channels = [values];
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(start, interval, &channels),
            range,
        )
}

/// `call` with group `g`'s whole source lent: `values` from 0 at
/// interval 1.
fn lent<T>(values: &[f64], call: impl FnOnce(&[MonotonicGroupRef<'_>]) -> T) -> T {
    let channels = [values];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    call(&[MonotonicGroupRef::new("g", &source)])
}

fn pair(config: renderer::Config, values: &[f64], start: f64, interval: f64, width: f32) -> Pair {
    let mut r = renderer();
    upload_full(&mut r, values, start, interval);
    let full = r
        .register_chart(config.clone(), vec![full_series(width)])
        .expect("full chart");
    let monotonic = r
        .register_monotonic_chart(config, vec![monotonic_series(width)])
        .expect("monotonic chart");
    set(&mut r, monotonic, values, start, interval);
    Pair { r, monotonic, full }
}

impl Pair {
    /// Both charts at `scale`: the full draw, and the monotonic draw (with
    /// its source when the scale is not the screen's).
    fn images(
        &mut self,
        scale: f32,
        values: &[f64],
        start: f64,
        interval: f64,
    ) -> (RasterImage, RasterImage) {
        let full = export(&mut self.r, self.full, scale).expect("full export");
        let channels = [values];
        let source = MonotonicSlices::new(start, interval, &channels);
        let monotonic = if scale == 1.0 {
            export(&mut self.r, self.monotonic, scale).expect("monotonic export")
        } else {
            export_with(
                &mut self.r,
                self.monotonic,
                scale,
                &[MonotonicGroupRef::new("g", &source)],
            )
        };
        (full, monotonic)
    }

    /// Sets the x range of both charts: the monotonic one by its full call
    /// (`values` from 0 at interval 1), the only call that sets it.
    fn set_x_range(&mut self, min: f64, max: f64, values: &[f64]) {
        let mut config = self.r.chart(self.full).expect("config").config().clone();
        config.bottom_x.min = min;
        config.bottom_x.max = max;
        self.r
            .chart_mut(self.full)
            .expect("x range")
            .set_config(config)
            .expect("x range");
        set_range(
            &mut self.r,
            self.monotonic,
            values,
            0.0,
            1.0,
            MonotonicRange::X { min, max },
        )
        .expect("x range by the full call");
    }
}

// ---------------------------------------------------------------------------
// M2: the envelope draw against the full draw
// ---------------------------------------------------------------------------

/// A view of at most 4 samples per pixel column keeps every sample: the
/// image is the full draw's at 1x and 2x, except where pieces overlap,
/// which the stroke blends once (`assert_stroke_within_full`).
#[test]
fn a_sparse_view_draws_the_full_line() {
    let values = signal_values(0..1_500);
    let config = bare_config(600, 300, (0.0, 1_499.0), (-1.6, 1.6));
    let mut p = pair(config, &values, 0.0, 1.0, 1.0);
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
        assert_stroke_within_full(&full, &monotonic, &format!("sparse at {scale}x"));
    }
}

/// Away from its joints a stroke's piece is the full draw's (#999): the
/// same coverage, the same derivative and the same samples. A fragment
/// writes one value to the samples it covers where the full draw writes
/// each sample's own, so the resolve may round one level apart, and a
/// sample on a quad's edge may fall either way (`assert_stroke_within_full`)
/// in a few pixels. Long pieces at 1x and 2x, a hairline and a wide
/// stroke, differ by more only near the points where two pieces meet.
#[test]
fn pieces_away_from_their_joints_draw_the_full_line() {
    let values: Vec<f64> = (0..13)
        .map(|i| [0.9, -1.1, 0.4, -0.3, 1.2, 1.0, -1.4][i % 7])
        .collect();
    let config = bare_config(600, 300, (0.0, 1_200.0), (-1.6, 1.6));
    let area = config.data_area().expect("area").0;
    for width in [1.0f32, 4.0] {
        let mut p = pair(config.clone(), &values, 0.0, 100.0, width);
        for scale in [1.0f32, 2.0] {
            let (full, monotonic) = p.images(scale, &values, 0.0, 100.0);
            let what = format!("w{width} at {scale}x");
            assert_stroke_within_full(&full, &monotonic, &what);
            let joints: Vec<(f32, f32)> = values
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let x = area.x as f32 + i as f32 / 12.0 * area.width as f32;
                    let y = area.y as f32 + (1.6 - v as f32) / 3.2 * area.height as f32;
                    (x * scale, y * scale)
                })
                .collect();
            let near = (width * 1.5 + 4.0) * scale;
            let mut differing = 0;
            let mut away = 0;
            for y in 0..full.height {
                for x in 0..full.width {
                    let at = ((y * full.width + x) * 4) as usize;
                    let apart = full.rgba[at..at + 4]
                        .iter()
                        .zip(&monotonic.rgba[at..at + 4])
                        .map(|(f, m)| f.abs_diff(*m))
                        .max()
                        .unwrap_or(0);
                    if apart <= 1 {
                        continue;
                    }
                    differing += 1;
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    if !joints
                        .iter()
                        .any(|&(jx, jy)| (px - jx).hypot(py - jy) <= near)
                    {
                        away += 1;
                    }
                }
            }
            assert!(differing > 0, "{what}: the joints blend once");
            assert!(
                away <= 8 * scale as usize,
                "{what}: {away} pixels differ away from every joint"
            );
        }
    }
}

/// A steep flank is drawn as wide as the style says (#999). Envelope
/// columns hold short pieces next to each other, and the full draw blended
/// their overlapping edges once per piece: a 1.5 px line read 2.1 px wide
/// at 1x and 1.9 at 2x, with a knot at every column. Each row across a
/// flank now holds the stroke's width of ink, within the antialiasing's
/// sub-pixel phase.
#[test]
fn steep_flanks_draw_the_stroke_width() {
    let n = 1_000_000;
    let width = 1.5f32;
    let values: Vec<f64> = (0..n)
        .map(|i| 0.155 * (i as f64 / n as f64 * 6.0 * std::f64::consts::TAU).sin())
        .collect();
    let config = bare_config(800, 500, (0.0, (n - 1) as f64), (-0.2, 0.2));
    let area = config.data_area().expect("area").0;
    // An opaque and a translucent stroke: the translucent one's ink is
    // its opacity times the width.
    for opacity in [1.0f32, 0.5] {
        let mut r = renderer();
        let id = r
            .register_monotonic_chart(
                config.clone(),
                vec![
                    SeriesConfig::monotonic_line("m", "g", 0)
                        .color(Color { a: opacity, ..BLUE })
                        .width(width),
                ],
            )
            .expect("chart");
        set(&mut r, id, &values, 0.0, 1.0);
        for scale in [1.0f32, 2.0] {
            let monotonic = if scale == 1.0 {
                export(&mut r, id, scale).expect("export")
            } else {
                lent(&values, |groups| export_with(&mut r, id, scale, groups))
            };
            let s = scale as u32;
            // The first falling zero crossing, at a twelfth of the plot:
            // the flank's middle third of the plot height, 12 px each side.
            let centre = (area.x as f32 + area.width as f32 / 12.0) * scale;
            let (x0, x1) = (
                (centre - 12.0 * scale) as u32,
                (centre + 12.0 * scale) as u32,
            );
            let (y0, y1) = (
                (area.y + area.height / 3) * s,
                (area.y + area.height * 2 / 3) * s,
            );
            let rows: Vec<f32> = (y0..y1)
                .map(|y| {
                    (x0..x1)
                        .map(|x| {
                            f32::from(monotonic.rgba[((y * monotonic.width + x) * 4 + 3) as usize])
                        })
                        .sum::<f32>()
                        / 255.0
                        / scale
                        / opacity
                })
                .collect();
            if std::env::var_os("FIGGY_TEST_MONO_REPORT").is_some() {
                for (i, ink) in rows.iter().enumerate() {
                    if *ink > width + 0.2 || *ink < width - 0.2 {
                        eprintln!(
                            "MONO_REPORT flank opacity {opacity} at {scale}x: row {} holds {ink:.3} px",
                            y0 + i as u32
                        );
                    }
                }
                if let Some(dir) = std::env::var_os("FIGGY_TEST_MONO_DUMP") {
                    monotonic
                        .save_png(std::path::PathBuf::from(dir).join(format!(
                            "flank_{}_{}x.png",
                            (opacity * 100.0) as u32,
                            s
                        )))
                        .expect("dump flank");
                }
            }
            let mean = rows.iter().sum::<f32>() / rows.len() as f32;
            let (least, most) = rows
                .iter()
                .fold((f32::MAX, 0.0f32), |(l, m), &r| (l.min(r), m.max(r)));
            assert!(
                (mean - width).abs() <= 0.1 && least >= width - 0.25 && most <= width + 0.3,
                "opacity {opacity} at {scale}x: the flank's rows hold {least:.2}..{most:.2} px \
                 of ink (mean {mean:.2}), the stroke is {width} px"
            );
        }
    }
}

/// A dense view (hundreds of samples per column) paints the full draw's
/// pixels within one pixel, at 1x and 2x, for a hairline and a thick line.
#[test]
fn a_dense_view_paints_within_one_pixel_of_the_full_line() {
    let values = signal_values(0..200_000);
    for width in [1.0, 3.0] {
        let config = bare_config(600, 300, (0.0, 199_999.0), (-1.6, 1.6));
        let mut p = pair(config, &values, 0.0, 1.0, width);
        for scale in [1.0, 2.0] {
            let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
            assert_within_one_pixel(&full, &monotonic, &format!("dense w{width} at {scale}x"));
        }
    }
}

/// About 4.5 samples per column: a dense view whose columns are dense and
/// sparse in turn, at 1x and 2x (9 samples per column there).
#[test]
fn a_mixed_view_paints_within_one_pixel_of_the_full_line() {
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let data_width = config.data_area().expect("area").0.width as usize;
    let n = data_width * 9 / 2;
    let interval = 1.0 / (n - 1) as f64;
    let values = signal_values(0..n);
    let mut p = pair(config, &values, 0.0, interval, 1.0);
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, interval);
        assert_within_one_pixel(&full, &monotonic, &format!("mixed at {scale}x"));
    }
}

/// Zooming in turns a dense view sparse and zooming out turns it dense
/// again; each range change is a full call, and each image is the full
/// draw's (the full draw's but for overlaps when sparse).
#[test]
fn zooming_switches_between_dense_and_sparse() {
    let values = signal_values(0..100_000);
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let mut p = pair(config, &values, 0.0, 1.0, 1.0);
    for (min, max, sparse) in [
        (40_000.0, 40_900.0, true),
        (0.0, 99_999.0, false),
        (10_000.0, 10_500.5, true),
    ] {
        // The document editor cannot zoom: the edit is refused.
        let mut zoomed =
            p.r.monotonic_chart_ref(p.monotonic)
                .expect("config")
                .config()
                .clone();
        zoomed.bottom_x.min = min;
        zoomed.bottom_x.max = max;
        assert!(mapping_edit(edit(&mut p.r, p.monotonic, zoomed)));
        p.set_x_range(min, max, &values);
        let (full, monotonic) = p.images(1.0, &values, 0.0, 1.0);
        if sparse {
            assert_stroke_within_full(&full, &monotonic, &format!("zoom {min}..{max}"));
        } else {
            assert_within_one_pixel(&full, &monotonic, &format!("zoom {min}..{max}"));
        }
    }
}

/// A stroke paints into the plot from samples outside it, so the envelope
/// keeps a fixed 64 pixel columns beyond each edge at the scale it is drawn
/// at, whatever the stroke width (a width is a style edit). The documented
/// limit: strokes up to about 120 device pixels wide draw their edges as
/// the full line does; a wider one may miss ink at the plot's edges.
/// Zoomed into sparse windows, 40 and 60 px strokes at 1x and at 2x (80
/// and 120 device pixels) are the full line's but for its overlaps
/// (`assert_stroke_within_full`).
#[test]
fn strokes_up_to_the_margin_limit_draw_their_edges() {
    let values = signal_values(0..100_000);
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    for width in [40.0, 60.0] {
        let mut p = pair(config.clone(), &values, 0.0, 1.0, width);
        for (min, max) in [(40_000.0, 40_900.0), (10_000.0, 10_500.5)] {
            p.set_x_range(min, max, &values);
            for scale in [1.0, 2.0] {
                let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
                assert_stroke_within_full(
                    &full,
                    &monotonic,
                    &format!("{width} px stroke, zoom {min}..{max} at {scale}x"),
                );
            }
        }
    }
}

/// Appending in pieces, the last one past the x range, gives the image of a
/// full call on all the samples, byte for byte, and the full draw's within
/// one pixel.
#[test]
fn appends_draw_as_a_full_call_would() {
    let n = 120_000;
    let values = signal_values(0..n);
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let mut p = pair(config.clone(), &values[..10_000], 0.0, 1.0, 1.0);
    let mut at = 10_000;
    for step in [1, 7, 3_333, 50_000, n - 10_000 - 1 - 7 - 3_333 - 50_000] {
        let piece = [&values[at..at + step]];
        let update =
            p.r.monotonic_chart(p.monotonic)
                .expect("monotonic chart")
                .append_monotonic(
                    "g",
                    &MonotonicSlices::new(0.0, 1.0, &piece),
                    MonotonicAppend::new(false),
                )
                .expect("append");
        at += step;
        assert_eq!(update.len, at);
    }
    // A fresh chart with one full call on every sample.
    let fresh =
        p.r.register_monotonic_chart(config, vec![named_monotonic("fresh", 1.0)])
            .expect("fresh");
    set(&mut p.r, fresh, &values, 0.0, 1.0);
    upload_full(&mut p.r, &values, 0.0, 1.0);
    let appended = export(&mut p.r, p.monotonic, 1.0).expect("appended");
    let full_call = export(&mut p.r, fresh, 1.0).expect("full call");
    let full = export(&mut p.r, p.full, 1.0).expect("full");
    assert_identical(&appended, &full_call, "appended against a full call");
    assert_within_one_pixel(&full, &appended, "appended against the full draw");
}

/// A window of 100 samples per pixel column slides by whole columns: the
/// x range moves by exactly `k × interval` in the document, the image is a
/// full call's on the moved window byte for byte, and the full draw's
/// within one pixel. A full call after the slides rebuilds from scratch.
#[test]
fn whole_column_slides_draw_as_a_full_call_would() {
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let width = config.data_area().expect("area").0.width as usize;
    let per_column = 100;
    let window = width * per_column;
    let n = window + 20 * per_column;
    let values = signal_values(0..n);
    let mut config = config;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = window as f64;
    let mut p = pair(config.clone(), &values[..window], 0.0, 1.0, 1.0);
    let mut at = window;
    for columns in [1, 3, 5, 11] {
        let k = columns * per_column;
        let piece = [&values[at..at + k]];
        let update =
            p.r.monotonic_chart(p.monotonic)
                .expect("monotonic chart")
                .append_monotonic(
                    "g",
                    &MonotonicSlices::new(0.0, 1.0, &piece),
                    MonotonicAppend::new(true),
                )
                .expect("slide");
        at += k;
        let moved = (at - window) as f64;
        assert_eq!(update.x_range, (moved, moved + window as f64));
        assert_eq!(update.pixel_offset, 0.0);
        let stored =
            p.r.monotonic_chart_ref(p.monotonic)
                .expect("config")
                .config();
        assert_eq!(
            (stored.bottom_x.min, stored.bottom_x.max),
            (moved, moved + window as f64),
            "the slide writes the moved range to the document"
        );
        let mut fresh_config = config.clone();
        fresh_config.bottom_x.min = moved;
        fresh_config.bottom_x.max = moved + window as f64;
        let fresh =
            p.r.register_monotonic_chart(fresh_config, vec![named_monotonic("fresh", 1.0)])
                .expect("fresh");
        set(&mut p.r, fresh, &values[..at], 0.0, 1.0);
        let slid = export(&mut p.r, p.monotonic, 1.0).expect("slid");
        let full_call = export(&mut p.r, fresh, 1.0).expect("full call");
        assert_identical(&slid, &full_call, &format!("slid by {columns} columns"));
        p.r.monotonic_chart(fresh)
            .expect("fresh")
            .remove()
            .expect("remove fresh");
        let mut config = p.r.chart(p.full).expect("config").config().clone();
        config.bottom_x.min = moved;
        config.bottom_x.max = moved + window as f64;
        p.r.chart_mut(p.full)
            .expect("the slid range")
            .set_config(config)
            .expect("the slid range");
        // The monotonic chart's document rewritten with the values the
        // slide wrote: no mapping change, so the editor takes it.
        let config =
            p.r.monotonic_chart_ref(p.monotonic)
                .expect("config")
                .config()
                .clone();
        edit(&mut p.r, p.monotonic, config).expect("the slid range");
        upload_full(&mut p.r, &values[..at], 0.0, 1.0);
        let full = export(&mut p.r, p.full, 1.0).expect("full");
        assert_within_one_pixel(&full, &slid, &format!("slid by {columns} columns"));
        // The range was rewritten with the same values: still the slid
        // envelope's mapping, so it draws without the source.
        assert_identical(
            &export(&mut p.r, p.monotonic, 1.0).expect("unchanged"),
            &slid,
            "an identical range edit",
        );
        set(&mut p.r, p.monotonic, &values[..at], 0.0, 1.0);
        assert_identical(
            &export(&mut p.r, p.monotonic, 1.0).expect("rebuilt"),
            &full_call,
            "a full call after the slides",
        );
    }
}

/// Slides by parts of a column keep the columns anchored and offset the
/// window by a fraction of a pixel: the image stays within one pixel of the
/// full draw of the same window.
#[test]
fn fractional_slides_stay_within_a_sub_pixel_offset() {
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let width = config.data_area().expect("area").0.width as usize;
    let window = width * 37;
    let n = window + 30_000;
    let values = signal_values(0..n);
    let mut config = config;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = window as f64;
    let mut p = pair(config, &values[..window], 0.0, 1.0, 1.0);
    let mut at = window;
    for k in [1, 13, 1_000, 25_000] {
        let piece = [&values[at..at + k]];
        let update =
            p.r.monotonic_chart(p.monotonic)
                .expect("monotonic chart")
                .append_monotonic(
                    "g",
                    &MonotonicSlices::new(0.0, 1.0, &piece),
                    MonotonicAppend::new(true),
                )
                .expect("slide");
        at += k;
        let moved = (at - window) as f64;
        assert_eq!(update.x_range, (moved, moved + window as f64));
        assert!((0.0..1.0).contains(&update.pixel_offset));
        let mut config = p.r.chart(p.full).expect("config").config().clone();
        config.bottom_x.min = moved;
        config.bottom_x.max = moved + window as f64;
        p.r.chart_mut(p.full)
            .expect("full range")
            .set_config(config)
            .expect("full range");
        upload_full(&mut p.r, &values[..at], 0.0, 1.0);
        let full = export(&mut p.r, p.full, 1.0).expect("full");
        let slid = export(&mut p.r, p.monotonic, 1.0).expect("slid");
        assert_within_one_pixel(&full, &slid, &format!("slid by {k} samples"));
    }
}

/// A NaN gap narrower than one pixel column is drawn joined: the image is
/// the full draw's within one pixel and the line crosses the gap's column.
/// A gap several columns wide breaks the line in both draws.
#[test]
fn sub_pixel_gaps_draw_joined_and_wider_gaps_break() {
    let n = 100_000;
    let mut values = signal_values(0..n);
    // A one-sample gap inside a column, and a gap of 2 000 samples (about
    // 9 columns).
    values[30_017] = f64::NAN;
    for value in &mut values[60_000..62_000] {
        *value = f64::NAN;
    }
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-1.6, 1.6));
    let mut p = pair(config.clone(), &values, 0.0, 1.0, 1.0);
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
        assert_within_one_pixel(&full, &monotonic, &format!("gaps at {scale}x"));
    }
    let area = config.data_area().expect("area").0;
    let column_of = |i: usize| area.x + (i as f64 / (n - 1) as f64 * f64::from(area.width)) as u32;
    let monotonic = export(&mut p.r, p.monotonic, 1.0).expect("export");
    let full = export(&mut p.r, p.full, 1.0).expect("export");
    // Inside the frame the axes draw around the data area.
    let inked = |img: &RasterImage, x: u32| {
        (area.y + 2..area.y + area.height - 2).any(|y| painted(img, x, y))
    };
    assert!(
        inked(&monotonic, column_of(30_017)),
        "a sub-pixel gap is drawn joined"
    );
    for img in [&monotonic, &full] {
        assert!(
            !inked(img, column_of(61_000)),
            "a gap several columns wide breaks the line"
        );
    }
}

/// Every element type draws as its `f64` conversion, from per-channel
/// slices and from an interleaved buffer whose other columns are never
/// drawn and whose trailing partial frame is not counted.
#[test]
fn every_element_type_draws_as_its_f64_conversion() {
    let n = 40_000;
    let base = signal_values(0..n);
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-150.0, 300.0));
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    macro_rules! typed {
        ($t:ty, $f:expr) => {{
            let typed: Vec<$t> = base.iter().map($f).collect();
            let as_f64: Vec<f64> = typed.iter().map(|&v| v as f64).collect();
            set(&mut r, id, &as_f64, 0.0, 1.0);
            let reference = export(&mut r, id, 1.0).expect("reference");
            let channels = [typed.as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            let range = x_range(&r, id);
            r.monotonic_chart(id)
                .expect("monotonic chart")
                .set_monotonic("g", &source, range)
                .expect("slices");
            let sliced = export(&mut r, id, 1.0).expect("slices");
            assert_identical(&reference, &sliced, stringify!($t));
            // Frames of three values: the drawn column between two the
            // series never names.
            let mut frames: Vec<$t> = Vec::with_capacity(n * 3 + 2);
            for &v in &typed {
                frames.extend([v, v, v]);
            }
            frames.extend([typed[0], typed[0]]);
            let columns = [1usize];
            let source = MonotonicInterleaved::new(0.0, 1.0, &frames, 3, &columns).expect("source");
            assert_eq!(source.len(), n);
            let range = x_range(&r, id);
            r.monotonic_chart(id)
                .expect("monotonic chart")
                .set_monotonic("g", &source, range)
                .expect("interleaved");
            let interleaved = export(&mut r, id, 1.0).expect("interleaved");
            assert_identical(
                &reference,
                &interleaved,
                concat!(stringify!($t), " interleaved"),
            );
        }};
    }
    typed!(f64, |&v| v * 100.0);
    typed!(f32, |&v| (v * 100.0) as f32);
    typed!(i32, |&v| (v * 100.0) as i32);
    typed!(i16, |&v| (v * 100.0) as i16);
    typed!(u16, |&v| (v * 100.0 + 150.0) as u16);
    typed!(u8, |&v| (v * 60.0 + 120.0) as u8);
}

#[test]
fn threads_draw_the_same_line_962() {
    // Past twice the share each thread takes, so four threads do split it.
    let n = 6_000_007;
    let typed: Vec<i16> = (0..n)
        .map(|i| {
            let noise = ((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as f64;
            (signal(i % 40_000) * 300.0 + noise) as i16
        })
        .collect();
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-500.0, 1_500.0));
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    let channels = [typed.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    let draw = |r: &mut Renderer, threads: usize, range: MonotonicRange| {
        r.set_monotonic_threads(threads);
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic("g", &source, range)
            .expect("set_monotonic");
        export(r, id, 1.0).expect("export")
    };
    let whole = x_range(&r, id);
    let zoomed = MonotonicRange::X {
        min: 1_000_000.0,
        max: 5_500_000.0,
    };
    for range in [whole, zoomed] {
        let one = draw(&mut r, 1, range);
        let inked = (0..one.width)
            .filter(|&x| (0..one.height).any(|y| painted(&one, x, y)))
            .count();
        assert!(inked > 400, "the line crosses the plot: {inked} columns");
        for threads in [2, 4, 7] {
            let many = draw(&mut r, threads, range);
            assert_identical(&one, &many, &format!("{threads} threads, {range:?}"));
        }
    }
    r.set_monotonic_threads(0);
    assert_eq!(r.monotonic_threads(), 1);
}

// ---------------------------------------------------------------------------
// The x-to-pixel mapping: what needs the source and what does not
// ---------------------------------------------------------------------------

/// One monotonic chart over `values` (dense: 100 000 samples) on its own
/// renderer.
/// The x range chart `id`'s document has, as the full call keeps it.
fn x_range(r: &Renderer, id: MonotonicChartId) -> MonotonicRange {
    let (min, max) = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .bottom_x
        .data_range();
    MonotonicRange::X { min, max }
}

fn single(values: &[f64]) -> (Renderer, MonotonicChartId) {
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, (values.len() - 1) as f64), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    set(&mut r, id, values, 0.0, 1.0);
    (r, id)
}

/// The image a fresh renderer draws for `config` and the series after one
/// full call on `values`.
fn fresh_image(config: &renderer::Config, series: &[SeriesConfig], values: &[f64]) -> RasterImage {
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config.clone(), series.to_vec())
        .expect("fresh chart");
    set(&mut r, id, values, 0.0, 1.0);
    export(&mut r, id, 1.0).expect("fresh export")
}

fn needs(r: &Renderer, id: MonotonicChartId) -> Vec<(String, MappingChange)> {
    r.monotonic_chart_ref(id)
        .expect("needs_source")
        .needs_source()
        .expect("needs_source")
        .into_iter()
        .map(|need| {
            assert_eq!(need.group, "g");
            (need.series_id, need.change)
        })
        .collect()
}

/// `result` is the editor's refusal of a mapping edit.
fn mapping_edit<T: std::fmt::Debug>(result: Result<T, FiggyError>) -> bool {
    matches!(
        result,
        Err(FiggyError::InvalidConfig {
            kind: renderer::RuleKind::MonotonicMappingEdit,
            ..
        })
    )
}

fn requires(result: Result<RasterImage, FiggyError>, change: MappingChange) -> bool {
    matches!(
        result,
        Err(FiggyError::MonotonicSourceRequired { change: c, ref series_id }) if c == change && series_id == "m"
    )
}

/// The document, display and image a refused call must leave as they were.
struct Before {
    config: renderer::Config,
    series: Vec<SeriesConfig>,
    image: RasterImage,
}

impl Before {
    fn of(r: &mut Renderer, id: MonotonicChartId) -> Self {
        Self {
            config: r.monotonic_chart_ref(id).expect("config").config().clone(),
            series: r.monotonic_chart_ref(id).expect("series").series().to_vec(),
            image: export(r, id, 1.0).expect("image"),
        }
    }

    /// The document, the series, the envelopes and the image are as they
    /// were.
    fn unchanged(&self, r: &mut Renderer, id: MonotonicChartId, what: &str) {
        assert_eq!(
            r.monotonic_chart_ref(id).expect("config").config(),
            &self.config,
            "{what}: document"
        );
        assert_eq!(
            r.monotonic_chart_ref(id).expect("series").series(),
            self.series.as_slice(),
            "{what}: series"
        );
        assert!(needs(r, id).is_empty(), "{what}: envelopes kept");
        assert_identical(&export(r, id, 1.0).expect(what), &self.image, what);
    }

    /// A call that would move the mapping without the source was refused,
    /// naming the series and the change, and changed nothing.
    fn refused(
        &self,
        r: &mut Renderer,
        id: MonotonicChartId,
        result: Result<(), FiggyError>,
        change: MappingChange,
        what: &str,
    ) {
        assert!(
            matches!(
                &result,
                Err(FiggyError::MonotonicSourceRequired { series_id, change: c })
                    if series_id == "m" && *c == change
            ),
            "{what}: {result:?}"
        );
        self.unchanged(r, id, what);
    }
}

/// A pick at the middle of chart `id`'s data area, as its display shows it.
fn pick_middle(r: &mut Renderer, id: MonotonicChartId) -> Result<(), FiggyError> {
    let config = r.monotonic_chart_ref(id)?.config().clone();
    // The pick reads the ink an on-screen prepare draws (#498); a prepare
    // needs no source either.
    let chart = renderer::Chart::new(config.clone());
    let mut view =
        r.create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())?;
    r.prepare_monotonic(&mut [renderer::MonotonicChartDrawItem {
        chart: id,
        view: &mut view,
    }])?;
    let area = config.data_area().expect("area").0;
    let request = renderer::GpuPickRequest::new(
        [
            (area.x + area.width / 2) as f32,
            (area.y + area.height / 2) as f32,
        ],
        config.chart_area.0,
        1.0,
        4.0,
    );
    r.monotonic_chart(id)?.pick_data(request).map(|_| ())
}

/// A monotonic chart is reached only through its handle (#271): the
/// general calls take a `ChartId`, which a monotonic chart never hands out,
/// so none can move its mapping. Its document editor (`MonotonicConfig`)
/// has no setter for the mapping, and every edit that would move it (the x
/// range, scale, breaks or direction, the chart area, a layout or plot edge)
/// is refused with `RuleKind::MonotonicMappingEdit`, leaving the document,
/// the envelope and the image as they were. A monotonic line series lives
/// only in a monotonic chart: the general registration and series calls
/// refuse it. Before its first full call a series has no data: it draws
/// nothing and `needs_source` names it.
#[test]
fn only_the_monotonic_calls_move_the_mapping() {
    use renderer::layout::{Element, NudgeResult, Side};
    let values = signal_values(0..100_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(config.clone(), vec![monotonic_series(1.0)])
        .expect("chart");
    assert_eq!(needs(&r, id), [("m".to_string(), MappingChange::NotBuilt)]);
    let empty = export(&mut r, id, 1.0).expect("nothing to draw");
    set(&mut r, id, &values, 0.0, 1.0);
    assert!(needs(&r, id).is_empty());
    assert!(differing(&empty, &export(&mut r, id, 1.0).expect("built")) > 0);

    type Edit = fn(&mut renderer::Config);
    let edits: [(&str, Edit); 7] = [
        ("x range", |c| c.bottom_x.max = 50_000.0),
        ("chart area", |c| c.chart_area.0.width = 500),
        ("layout", |c| c.left_y.out_margin += 40.0),
        ("inversion", |c| c.bottom_x.inverted = true),
        ("x scale", |c| {
            c.bottom_x.scale = renderer::config::AxisScale::Logarithmic;
            c.bottom_x.min = 1.0;
        }),
        ("breaks", |c| {
            c.bottom_x.breaks = Some(
                renderer::config::AxisBreaks::new()
                    .with_ranges(vec![renderer::config::AxisBreak::new(40_000.0, 50_000.0)]),
            )
        }),
        ("plot edge", |c| c.right_y.out_margin += 30.0),
    ];
    let before = Before::of(&mut r, id);
    for (what, change) in edits {
        let mut next = r.monotonic_chart_ref(id).expect("config").config().clone();
        change(&mut next);
        assert!(mapping_edit(edit(&mut r, id, next)), "{what}");
        before.unchanged(&mut r, id, what);
        pick_middle(&mut r, id).expect("a pick never needs the source");
    }
    // The typed editor has no x range; a drag of a plot edge that changes
    // the plot's width is rejected.
    let measure = renderer::CpuTextMeasure::for_style(&before.config.draw_style);
    let refused = r
        .monotonic_chart(id)
        .expect("chart")
        .edit_config(|editor| {
            (
                editor.axis(Side::Bottom).set_range(0.0, 10.0),
                editor.nudge(Element::DataAreaEdge(Side::Right), &measure, -30.0, 0.0),
                editor.nudge(Element::DataAreaEdge(Side::Left), &measure, 20.0, 0.0),
                editor.axis(Side::Left).set_range(-3.0, 3.0),
            )
        })
        .expect("edit");
    assert_eq!(refused.0, Err(renderer::RuleKind::MonotonicMappingEdit));
    assert!(matches!(refused.1, NudgeResult::Rejected(_)));
    assert!(matches!(refused.2, NudgeResult::Rejected(_)));
    assert_eq!(refused.3, Ok(()), "a y range is not mapping");
    let edited = r.monotonic_chart_ref(id).expect("config").config();
    assert_eq!((edited.left_y.min, edited.left_y.max), (-3.0, 3.0));
    assert_eq!(
        edited.data_area().expect("area"),
        before.config.data_area().expect("area")
    );

    // The general calls refuse a monotonic line series.
    let general = |result: Result<(), FiggyError>| {
        matches!(
            result,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicGeneralChart,
                ..
            })
        )
    };
    assert!(general(
        r.register_chart(config.clone(), vec![monotonic_series(1.0)])
            .map(|_| ())
    ));
    upload_full(&mut r, &values, 0.0, 1.0);
    let plain = r
        .register_chart(config.clone(), vec![full_series(1.0)])
        .expect("general chart");
    assert!(general(r.chart_mut(plain).and_then(|mut chart| {
        chart.set_series(vec![monotonic_series(1.0)])
    })));
    assert!(general(r.chart_mut(plain).and_then(|mut chart| {
        chart.set_state(config.clone(), vec![monotonic_series(1.0)])
    })));

    // A logarithmic or broken x axis is refused at registration.
    let mut log = config.clone();
    log.bottom_x.scale = renderer::config::AxisScale::Logarithmic;
    log.bottom_x.min = 1.0;
    assert!(matches!(
        r.register_monotonic_chart(log, vec![named_monotonic("l", 1.0)]),
        Err(FiggyError::InvalidSeriesConfig {
            kind: renderer::RuleKind::MonotonicXAxis,
            ..
        })
    ));
}

/// `set_monotonic` is the only call that sets a monotonic series' x range:
/// the range it takes is written to the document and the image is what a
/// fresh renderer draws at that range. A range that is not finite and
/// increasing is refused and changes nothing.
#[test]
fn set_monotonic_sets_the_x_range() {
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    for (min, max) in [(20_000.0, 50_000.0), (0.0, 99_999.0), (-500.0, 120_000.0)] {
        set_range(
            &mut r,
            id,
            &values,
            0.0,
            1.0,
            MonotonicRange::X { min, max },
        )
        .expect("range");
        let config = r.monotonic_chart_ref(id).expect("config").config().clone();
        assert_eq!((config.bottom_x.min, config.bottom_x.max), (min, max));
        assert!(needs(&r, id).is_empty());
        assert_identical(
            &export(&mut r, id, 1.0).expect("ranged"),
            &fresh_image(&config, &[monotonic_series(1.0)], &values),
            &format!("{min}..{max}"),
        );
    }
    let before = Before::of(&mut r, id);
    for (min, max) in [
        (5.0, 5.0),
        (9.0, 1.0),
        (f64::NAN, 1.0),
        (0.0, f64::INFINITY),
    ] {
        let refused = set_range(
            &mut r,
            id,
            &values,
            0.0,
            1.0,
            MonotonicRange::X { min, max },
        );
        assert!(
            matches!(
                refused,
                Err(FiggyError::InvalidConfig {
                    kind: renderer::RuleKind::MonotonicRange,
                    ..
                })
            ),
            "{min}..{max}: {refused:?}"
        );
    }
    assert_eq!(
        r.monotonic_chart_ref(id).expect("config").config(),
        &before.config
    );
    assert_identical(
        &export(&mut r, id, 1.0).expect("kept"),
        &before.image,
        "kept",
    );
}

/// `resize_monotonic` is the resize call of a chart with monotonic series:
/// a new chart area or display surface, each group whose plot it moves to
/// other device pixels reduced again from its source in the same call. The
/// image is what a fresh renderer draws after one full call. Without a
/// source a moved group needs it is refused and changes nothing; a resize
/// that moves nothing needs none.
#[test]
fn resize_monotonic_reduces_the_moved_groups_again() {
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    let area = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .chart_area
        .0;
    let narrower = Rect { width: 500, ..area };
    let before = Before::of(&mut r, id);
    let refused = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .resize(narrower, None, None, &[]);
    before.refused(&mut r, id, refused, MappingChange::PlotWidth, "no source");
    lent(&values, |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, groups)
    })
    .expect("chart area");
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!(config.chart_area.0, narrower);
    assert!(needs(&r, id).is_empty());
    pick_middle(&mut r, id).expect("pick");
    assert_identical(
        &export(&mut r, id, 1.0).expect("resized"),
        &fresh_image(&config, &[monotonic_series(1.0)], &values),
        "chart area",
    );
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .resize(narrower, None, None, &[])
        .expect("an unchanged size moves nothing");

    // A display at another size and scale (a DPI change) maps the plot to
    // other device pixels; so does removing it.
    lent(&values, |groups| {
        r.monotonic_chart(id).expect("monotonic chart").resize(
            narrower,
            None,
            Some((1000, 600)),
            groups,
        )
    })
    .expect("display");
    assert!(needs(&r, id).is_empty(), "display");
    assert!(matches!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, &[]),
        Err(FiggyError::MonotonicSourceRequired {
            change: MappingChange::PlotWidth,
            ..
        })
    ));
    lent(&values, |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, groups)
    })
    .expect("no display");
    assert_identical(
        &export(&mut r, id, 1.0).expect("no display"),
        &fresh_image(&config, &[monotonic_series(1.0)], &values),
        "no display",
    );
}

/// `fit_layout` fits a registered chart's layout to its labels and titles
/// (`layout::auto_layout`) and applies it. On a chart with monotonic series
/// it can move the plot's edges, so it takes the source: without it such a
/// fit is refused and changes nothing; with it the image is what a fresh
/// renderer draws at the fitted layout; a fit that moves nothing (the
/// layout fitted already) needs none.
#[test]
fn fit_layout_takes_the_source_when_it_moves_the_plot() {
    let values = signal_values(0..100_000);
    let mut r = renderer();
    let mut config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    // A band too narrow for its labels: the fit grows it.
    config.left_y.out_margin = 2.0;
    let id = r
        .register_monotonic_chart(config.clone(), vec![monotonic_series(1.0)])
        .expect("chart");
    set(&mut r, id, &values, 0.0, 1.0);
    // The document the full call left (it plans the x ticks for its range).
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let laid_out = renderer::layout::auto_layout(&config, &measure);
    assert_ne!(
        laid_out.data_area().expect("area").0.width,
        config.data_area().expect("area").0.width,
        "the fit moves the plot's edges"
    );
    let before = Before::of(&mut r, id);
    let refused = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .fit_layout(&[]);
    before.refused(&mut r, id, refused, MappingChange::PlotWidth, "no source");
    lent(&values, |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .fit_layout(groups)
    })
    .expect("fit");
    assert_eq!(
        r.monotonic_chart_ref(id).expect("config").config(),
        &laid_out
    );
    assert!(needs(&r, id).is_empty());
    assert_identical(
        &export(&mut r, id, 1.0).expect("fitted"),
        &fresh_image(&laid_out, &[monotonic_series(1.0)], &values),
        "fitted",
    );
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .fit_layout(&[])
        .expect("a fitted layout moves nothing");
}

/// Draws and picks never need the source (#271): through a sweep of
/// general calls refused or applied, the four calls that take the source,
/// a series before its first full call, group and channel edits, series
/// added and removed, a sliding append and a chart cleared of its series,
/// every frame draws and every pick resolves.
#[test]
fn draws_and_picks_never_need_the_source() {
    let values = signal_values(0..50_000);
    let two = [values.as_slice(), values.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &two);
    let groups = [MonotonicGroupRef::new("g", &source)];
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 49_999.0), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(config.clone(), vec![monotonic_series(1.0)])
        .expect("chart");
    let check = |r: &mut Renderer, what: &str| {
        export(r, id, 1.0).unwrap_or_else(|e| panic!("{what}: draw {e}"));
        pick_middle(r, id).unwrap_or_else(|e| panic!("{what}: pick {e}"));
    };
    check(&mut r, "before any data");
    // General calls, applied or refused: the chart draws after each.
    let zoomed = {
        let mut c = config.clone();
        c.bottom_x.max = 9_999.0;
        c
    };
    let _ = edit(&mut r, id, zoomed.clone());
    check(&mut r, "a zoom before any data");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &source,
            MonotonicRange::X {
                min: 0.0,
                max: 49_999.0,
            },
        )
        .expect("data");
    check(&mut r, "data");
    let _ = edit(&mut r, id, zoomed);
    check(&mut r, "a refused zoom");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &source,
            MonotonicRange::X {
                min: 0.0,
                max: 9_999.0,
            },
        )
        .expect("zoom by the full call");
    check(&mut r, "zoomed");
    let mut y = r.monotonic_chart_ref(id).expect("config").config().clone();
    y.left_y.max = 3.0;
    edit(&mut r, id, y).expect("y range");
    check(&mut r, "y range");
    let series_steps: Vec<(&str, Vec<SeriesConfig>)> = vec![
        (
            "channel",
            vec![SeriesConfig::monotonic_line("m", "g", 1).color(BLUE)],
        ),
        (
            "added",
            vec![
                SeriesConfig::monotonic_line("m", "g", 1).color(BLUE),
                SeriesConfig::monotonic_line("n", "g", 0),
            ],
        ),
        (
            "other group",
            vec![
                SeriesConfig::monotonic_line("m", "g", 1).color(BLUE),
                SeriesConfig::monotonic_line("n", "h", 0),
            ],
        ),
        ("removed", Vec::new()),
        ("back", vec![monotonic_series(1.0)]),
    ];
    for (what, series) in series_steps {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_series(series)
            .expect(what);
        check(&mut r, what);
    }
    let area = {
        let mut area = config.chart_area.0;
        area.width = 480;
        area
    };
    let _ = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .resize(area, None, None, &[]);
    check(&mut r, "a refused resize");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .resize(area, None, None, &groups)
        .expect("resize");
    check(&mut r, "resized");
    let _ = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .fit_layout(&[]);
    check(&mut r, "a fit without the source");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .fit_layout(&groups)
        .expect("fit");
    check(&mut r, "fitted");
    // A sliding window ends at the data's end.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &source,
            MonotonicRange::X {
                min: 0.0,
                max: 49_999.0,
            },
        )
        .expect("the whole range");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &[&values[..100], &values[..100]]),
            MonotonicAppend::new(true),
        )
        .expect("slide");
    check(&mut r, "slid");
}

/// Every setting other than the four calls' works as on any chart, with no
/// source (#271): the legend, axis titles and their units, ticks, tick
/// labels and their format, the title, an annotation, a data selection and
/// decoration drags (title, legend, axis title, tick labels), and the
/// line's colour, width and style. None moves the plot area, so each draws
/// from the envelope the last full call built, as a fresh renderer draws
/// after one full call, byte for byte (the SSOT test checks that no
/// envelope column is written).
#[test]
fn every_other_setting_draws_without_the_source() {
    use renderer::Draggable as _;
    use renderer::layout::Side;
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    let measure = renderer::CpuTextMeasure::for_style(
        &r.monotonic_chart_ref(id).expect("c").config().draw_style,
    );
    type Edit = fn(&mut renderer::Config, &renderer::CpuTextMeasure);
    let edits: [(&str, Edit); 13] = [
        ("y range", |c, _| c.left_y.max = 3.0),
        ("legend", |c, _| {
            c.legend.visible = true;
            c.legend.content = renderer::text::RichText::plain("signal", Color::BLACK, 12.0, "");
        }),
        ("x title", |c, _| {
            c.bottom_x.title_option.text =
                renderer::text::RichText::plain("time (s)", Color::BLACK, 12.0, "");
            c.bottom_x.title_option.visible = true;
        }),
        ("y title and unit", |c, _| {
            c.left_y.title_option.text =
                renderer::text::RichText::plain("voltage (mV)", Color::BLACK, 12.0, "");
            c.left_y.title_option.visible = true;
        }),
        ("ticks", |c, _| {
            c.bottom_x.major_spacing = 10_000.0;
            c.bottom_x.minor_count = 4;
            c.left_y.major_spacing = 0.25;
        }),
        ("tick labels", |c, _| {
            c.bottom_x.label_style.font_size += 2.0;
            c.left_y.label_style.significant_digits = 2;
            c.left_y.label_style.color = Color::from_rgb8(120, 0, 0);
        }),
        ("title", |c, _| {
            c.chart_title.text =
                renderer::text::RichText::plain("monotonic", Color::BLACK, 14.0, "");
            c.chart_title.visible = true;
        }),
        ("annotation", |c, _| {
            c.annotations
                .items
                .push(renderer::Annotation::new(renderer::AnnotationKind::Text {
                    anchor: renderer::Anchor::Data {
                        x: 50_000.0,
                        y: 0.0,
                    },
                    text: renderer::text::RichText::plain("note", Color::BLACK, 12.0, ""),
                    box_style: None,
                    align: Default::default(),
                    angle_degrees: None,
                }));
        }),
        ("selection", |c, _| {
            c.picked_data = Some(
                renderer::DataSelectionsConfig::empty()
                    .with_visible(true)
                    .with_refs(vec![renderer::PickedDataRef::Point {
                        series_id: "m".into(),
                        source_id: None,
                        point_index: 0,
                    }]),
            );
        }),
        ("title drag", |c, m| {
            let moved = renderer::select::ChartTitleElement.drag_by(c, m, 12.0, 4.0);
            assert_eq!(moved, renderer::layout::NudgeResult::Moved);
        }),
        ("legend drag", |c, m| {
            let moved = renderer::select::LegendElement.drag_by(c, m, -20.0, 10.0);
            assert_eq!(moved, renderer::layout::NudgeResult::Moved);
        }),
        ("axis title drag", |c, m| {
            let element = renderer::select::AxisTitleElement { side: Side::Bottom };
            assert_eq!(
                element.drag_by(c, m, 0.0, 3.0),
                renderer::layout::NudgeResult::Moved
            );
        }),
        ("tick label drag", |c, m| {
            let element = renderer::select::AxisLabelElement { side: Side::Left };
            assert_eq!(
                element.drag_by(c, m, -3.0, 0.0),
                renderer::layout::NudgeResult::Moved
            );
        }),
    ];
    for (what, change) in edits {
        let mut next = r.monotonic_chart_ref(id).expect("config").config().clone();
        let area = next.data_area().expect("area").0;
        change(&mut next, &measure);
        assert_eq!(
            next.data_area().expect("area").0,
            area,
            "{what} keeps the plot area"
        );
        edit(&mut r, id, next.clone()).expect(what);
        assert!(needs(&r, id).is_empty(), "{what} needs no source");
        let drawn = export(&mut r, id, 1.0).expect(what);
        assert_identical(
            &drawn,
            &fresh_image(&next, &[monotonic_series(1.0)], &values),
            what,
        );
    }
    // The line's colour, width and style are the series' style.
    for (what, series) in [
        (
            "colour and width",
            SeriesConfig::monotonic_line("m", "g", 0)
                .color(Color::from_rgb8(200, 30, 30))
                .width(2.5),
        ),
        (
            "wide",
            SeriesConfig::monotonic_line("m", "g", 0)
                .color(Color::from_rgb8(200, 30, 30))
                .width(40.0),
        ),
        ("dash", {
            let mut series = SeriesConfig::monotonic_line("m", "g", 0).width(2.0);
            let renderer::DataRenderType::MonotonicLine(monotonic) = &mut series.render_type else {
                unreachable!()
            };
            monotonic.line.line_style = renderer::line::LineStylePreset::Dash;
            series
        }),
    ] {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_series(vec![series.clone()])
            .expect(what);
        assert!(needs(&r, id).is_empty(), "{what} needs no source");
        let config = r.monotonic_chart_ref(id).expect("config").config().clone();
        assert_identical(
            &export(&mut r, id, 1.0).expect(what),
            &fresh_image(&config, &[series], &values),
            what,
        );
    }
}

/// Autoscale is a flag of the full call (#271): the x range is fitted to
/// `start ..= start + (len - 1) × interval` by arithmetic, and the y range,
/// padded by 5 % on each side, to the lowest and highest value of the
/// envelope the same call reduces, which keeps every column's extremes, so
/// the data's own. The image is what a plain full call draws at those
/// ranges. On an overlay, the overlay's own y axis is fitted. The general
/// auto-fit refuses a chart with monotonic series.
#[test]
fn autoscale_fits_x_to_the_grid_and_y_to_the_reduction() {
    let values = signal_values(0..50_000);
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let pad = (hi - lo) * 0.05;
    let mut r = renderer();
    let config = bare_config(600, 300, (10.0, 20.0), (-9.0, 9.0));
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    let channels = [values.as_slice()];
    let source = MonotonicSlices::new(2.0, 0.5, &channels);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &source, MonotonicRange::Autoscale)
        .expect("autoscale");
    let fitted = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!(
        (fitted.bottom_x.min, fitted.bottom_x.max),
        (2.0, 2.0 + 49_999.0 * 0.5)
    );
    assert!(
        (fitted.left_y.min - (lo - pad)).abs() < 1e-12,
        "{:?}",
        fitted.left_y.min
    );
    assert!(
        (fitted.left_y.max - (hi + pad)).abs() < 1e-12,
        "{:?}",
        fitted.left_y.max
    );
    assert!(needs(&r, id).is_empty());
    let mut fresh = renderer();
    let plain = fresh
        .register_monotonic_chart(fitted.clone(), vec![monotonic_series(1.0)])
        .expect("fresh");
    let range = x_range(&fresh, plain);
    fresh
        .monotonic_chart(plain)
        .expect("monotonic chart")
        .set_monotonic("g", &source, range)
        .expect("plain");
    assert_identical(
        &export(&mut r, id, 1.0).expect("autoscaled"),
        &export(&mut fresh, plain, 1.0).expect("plain"),
        "autoscale draws as a plain full call at the fitted ranges",
    );

    // On an overlay, its own y axis.
    let mut layered = bare_config(600, 300, (0.0, 1.0), (-9.0, 9.0));
    layered.overlays.push(renderer::OverlayLayer::default());
    layered.overlays[0].series = vec!["o".to_string()];
    layered.overlays[0].y_axis.min = -100.0;
    layered.overlays[0].y_axis.max = 100.0;
    let id = r
        .register_monotonic_chart(layered, vec![named_monotonic("o", 1.0)])
        .expect("overlay chart");
    let from_zero = MonotonicSlices::new(0.0, 1.0, &channels);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &from_zero, MonotonicRange::Autoscale)
        .expect("overlay autoscale");
    let fitted = r.monotonic_chart_ref(id).expect("config").config();
    assert_eq!((fitted.bottom_x.min, fitted.bottom_x.max), (0.0, 49_999.0));
    let axis = &fitted.overlays[0].y_axis;
    assert!((axis.min - (lo - pad)).abs() < 1e-12 && (axis.max - (hi + pad)).abs() < 1e-12);
    assert_eq!(
        (fitted.left_y.min, fitted.left_y.max),
        (-9.0, 9.0),
        "the base axis stays"
    );
}

/// Autoscale of constant samples, and of one sample: an extent with no span
/// is widened around its value (a tenth of its magnitude on each side, 0.5
/// around zero), then padded as any other. Before 0.19.5 the axis stayed
/// where it was, with the samples out of view.
#[test]
fn autoscale_of_constant_samples_and_of_one_sample_puts_them_in_view() {
    let mut r = renderer();
    let config = bare_config(600, 300, (10.0, 20.0), (-9.0, 9.0));
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    let constant = vec![5.0_f64; 1000];
    let channels = [constant.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &source, MonotonicRange::Autoscale)
        .expect("autoscale");
    let fitted = r.monotonic_chart_ref(id).expect("config").config().clone();
    // 5 ± 0.5, padded by 5 % of that span on each side.
    assert!(
        (fitted.left_y.min - 4.45).abs() < 1e-12 && (fitted.left_y.max - 5.55).abs() < 1e-12,
        "{}..{}",
        fitted.left_y.min,
        fitted.left_y.max
    );

    let one = vec![-2.0_f64];
    let channels = [one.as_slice()];
    let source = MonotonicSlices::new(3.0, 1.0, &channels);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &source, MonotonicRange::Autoscale)
        .expect("autoscale one sample");
    let fitted = r.monotonic_chart_ref(id).expect("config").config();
    assert_eq!((fitted.bottom_x.min, fitted.bottom_x.max), (2.7, 3.3));
    assert!(fitted.left_y.min < -2.0 && -2.0 < fitted.left_y.max);
    assert!(needs(&r, id).is_empty());
}

/// Autoscale with several channels fits each y axis once, to the union of
/// the channels drawn on it: two channels on the base axis share one range
/// that holds both, whichever comes last, and a channel on an overlay fits
/// only the overlay's axis.
#[test]
fn autoscale_fits_each_y_axis_to_every_channel_on_it() {
    let low: Vec<f64> = (0..20_000).map(|i| -50.0 + (i % 7) as f64).collect();
    let high: Vec<f64> = (0..20_000).map(|i| 100.0 + (i % 11) as f64).collect();
    let mid: Vec<f64> = (0..20_000).map(|i| 3.0 + (i % 5) as f64).collect();
    let channels = [low.as_slice(), high.as_slice(), mid.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    let padded = |lo: f64, hi: f64| {
        let pad = (hi - lo) * 0.05;
        (lo - pad, hi + pad)
    };
    let close = |got: (f64, f64), want: (f64, f64)| {
        (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9
    };

    // Both orders: the last channel must not decide the range.
    for (first, second) in [(0, 1), (1, 0)] {
        let mut r = renderer();
        let config = bare_config(600, 300, (0.0, 1.0), (-1.0, 1.0));
        let series = vec![
            SeriesConfig::monotonic_line("a", "g", first).color(BLUE),
            SeriesConfig::monotonic_line("b", "g", second).color(BLUE),
        ];
        let id = r.register_monotonic_chart(config, series).expect("chart");
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic("g", &source, MonotonicRange::Autoscale)
            .expect("autoscale");
        let fitted = r.monotonic_chart_ref(id).expect("config").config();
        let got = (fitted.left_y.min, fitted.left_y.max);
        assert!(
            close(got, padded(-50.0, 110.0)),
            "order {first},{second}: {got:?}"
        );
    }

    // A base channel pair and an overlay channel: two axes, two fits.
    let mut r = renderer();
    let mut layered = bare_config(600, 300, (0.0, 1.0), (-1.0, 1.0));
    layered.overlays.push(renderer::OverlayLayer::default());
    layered.overlays[0].series = vec!["c".to_string()];
    let series = vec![
        SeriesConfig::monotonic_line("a", "g", 0).color(BLUE),
        SeriesConfig::monotonic_line("b", "g", 1).color(BLUE),
        SeriesConfig::monotonic_line("c", "g", 2).color(BLUE),
    ];
    let id = r.register_monotonic_chart(layered, series).expect("chart");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &source, MonotonicRange::Autoscale)
        .expect("autoscale");
    let fitted = r.monotonic_chart_ref(id).expect("config").config();
    let base = (fitted.left_y.min, fitted.left_y.max);
    assert!(close(base, padded(-50.0, 110.0)), "base {base:?}");
    let overlay = (fitted.overlays[0].y_axis.min, fitted.overlays[0].y_axis.max);
    assert!(close(overlay, padded(3.0, 7.0)), "overlay {overlay:?}");
}

/// The plot area dragged keeps its width and draws without the source. A
/// plot-area resize (the data area's handles) changes its width: it is a
/// resize, the plot rect passed to `resize_monotonic` with the sources, and
/// draws what a fresh renderer draws after one full call at the resized
/// layout. Without the sources it is refused and changes nothing, through
/// the document editor or the resize; a plot rect the margins cannot place
/// is refused too.
#[test]
fn a_plot_area_drag_keeps_the_envelope_and_a_resize_takes_the_source() {
    use renderer::{Draggable as _, Resizable as _};
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    let mut config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
    let area = renderer::select::DataAreaElement;
    let before = config.data_area().expect("area").0;
    assert_eq!(
        area.drag_by(&mut config, &measure, 6.0, 5.0),
        renderer::layout::NudgeResult::Moved
    );
    assert_eq!(config.data_area().expect("area").0.width, before.width);
    edit(&mut r, id, config.clone()).expect("drag");
    assert!(
        needs(&r, id).is_empty(),
        "a moved plot area keeps its width"
    );
    export(&mut r, id, 1.0).expect("dragged");

    // The handle's gesture proposes a plot rect.
    assert_eq!(
        area.resize_by(&mut config, &measure, renderer::ResizeHandle::E, -40.0, 0.0),
        renderer::layout::NudgeResult::Moved
    );
    assert_eq!(
        area.resize_by(&mut config, &measure, renderer::ResizeHandle::NW, 12.0, 8.0),
        renderer::layout::NudgeResult::Moved
    );
    let proposed = config.data_area().expect("area").0;
    let chart_area = config.chart_area.0;
    let before = Before::of(&mut r, id);
    let plain = edit(&mut r, id, config.clone());
    assert!(mapping_edit(plain), "the editor refuses a plot resize");
    before.unchanged(&mut r, id, "plain");
    let unsourced = r.monotonic_chart(id).expect("monotonic chart").resize(
        chart_area,
        Some(proposed),
        None,
        &[],
    );
    before.refused(&mut r, id, unsourced, MappingChange::PlotWidth, "no source");
    let outside = renderer::layout::Rect {
        x: chart_area.width + 10,
        ..proposed
    };
    assert!(matches!(
        lent(&values, |groups| r
            .monotonic_chart(id)
            .expect("monotonic chart")
            .resize(chart_area, Some(outside), None, groups)),
        Err(FiggyError::InvalidConfig {
            kind: renderer::RuleKind::NoFeasibleLayout,
            ..
        })
    ));
    assert_eq!(
        r.monotonic_chart_ref(id).expect("config").config(),
        &before.config
    );

    lent(&values, |groups| {
        r.monotonic_chart(id).expect("monotonic chart").resize(
            chart_area,
            Some(proposed),
            None,
            groups,
        )
    })
    .expect("plot-area resize");
    let resized = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!(resized.data_area().expect("area").0, proposed);
    assert!(needs(&r, id).is_empty());
    pick_middle(&mut r, id).expect("pick");
    assert_identical(
        &export(&mut r, id, 1.0).expect("resized"),
        &fresh_image(&resized, &[monotonic_series(1.0)], &values),
        "plot-area resize",
    );
}

/// `resize_monotonic` is atomic: the display and the document are planned
/// together. A display wider than the document at scale 1 alone keeps the
/// plot's device pixels and needs no source, but with a narrower chart area
/// the call moves the plot: without the source it is refused, and neither
/// the display nor the document changes.
#[test]
fn resize_monotonic_refuses_both_steps_or_applies_both() {
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    let area = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .chart_area
        .0;
    let narrower = Rect { width: 500, ..area };
    let placed = |r: &Renderer| {
        let (_, panel, scale) = r.monotonic_chart_ref(id).expect("display").display_config();
        (panel, scale)
    };
    let shown = placed(&r);
    let before = Before::of(&mut r, id);
    let refused = r.monotonic_chart(id).expect("monotonic chart").resize(
        narrower,
        None,
        Some((700, 300)),
        &[],
    );
    before.refused(&mut r, id, refused, MappingChange::PlotWidth, "both steps");
    assert_eq!(placed(&r), shown, "the display is not half applied");
    // The display step alone is accepted without a source, and undone.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .resize(area, None, Some((700, 300)), &[])
        .expect("the display alone");
    assert_ne!(placed(&r), shown);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .resize(area, None, None, &[])
        .expect("no display again");
    assert_eq!(placed(&r), shown);
    // Both steps with the source.
    lent(&values, |groups| {
        r.monotonic_chart(id).expect("monotonic chart").resize(
            narrower,
            None,
            Some((700, 300)),
            groups,
        )
    })
    .expect("both steps with the source");
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!(config.chart_area.0, narrower);
    assert!(needs(&r, id).is_empty());
    assert_identical(
        &export(&mut r, id, 1.0).expect("resized"),
        &fresh_image(&config, &[monotonic_series(1.0)], &values),
        "both steps",
    );
}

/// A 2x export maps to other device pixels: without the source it is
/// refused, with it it draws from an envelope that lives for the export
/// alone. PNG, SVG and PDF; the screen's envelope and the pool are left as
/// they were.
#[test]
fn an_export_at_2x_takes_the_sources() {
    let values = signal_values(0..100_000);
    let (mut r, id) = single(&values);
    let screen = export(&mut r, id, 1.0).expect("1x");
    let columns = r.logical_column_ids().count();
    assert!(requires(export(&mut r, id, 2.0), MappingChange::PlotWidth));
    let channels = [values.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    let groups = [MonotonicGroupRef::new("g", &source)];
    let image = export_with(&mut r, id, 2.0, &groups);
    assert_eq!((image.width, image.height), (1200, 600));
    let with = ExportSource::Monotonic {
        chart: id,
        monotonic: &groups,
    };
    let svg = r
        .export_svg(with, ExportOptions::document(2.0))
        .block_on()
        .expect("svg");
    assert!(svg.contains("<image"));
    r.export_pdf(with, ExportOptions::document(2.0))
        .block_on()
        .expect("pdf");
    #[cfg(not(target_arch = "wasm32"))]
    r.export_png_blocking(with, ExportOptions::panel(2.0))
        .expect("blocking png");
    // The sources a 1x export does not need change nothing.
    assert_identical(
        &export_with(&mut r, id, 1.0, &groups),
        &screen,
        "1x with sources",
    );
    assert_identical(
        &export(&mut r, id, 1.0).expect("1x"),
        &screen,
        "screen kept",
    );
    assert_eq!(
        r.logical_column_ids().count(),
        columns,
        "no transient column left"
    );
    assert!(needs(&r, id).is_empty());
}

// ---------------------------------------------------------------------------
// Interactions
// ---------------------------------------------------------------------------

/// The canvas pixel of `(x, y)` in data units on `config`'s data area.
fn pixel_of(config: &renderer::Config, x: f64, y: f64) -> [f32; 2] {
    let area = config.data_area().expect("area").0;
    let (x0, x1) = (config.bottom_x.min, config.bottom_x.max);
    let (y0, y1) = (config.left_y.min, config.left_y.max);
    [
        area.x as f32 + ((x - x0) / (x1 - x0)) as f32 * area.width as f32,
        area.y as f32 + ((y1 - y) / (y1 - y0)) as f32 * area.height as f32,
    ]
}

fn pick(r: &mut Renderer, id: MonotonicChartId, at: [f32; 2]) -> Option<renderer::PickedData> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("picker");
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    harness::show_monotonic_for_pick(r, id);
    r.monotonic_chart(id)
        .expect("chart")
        .pick_data(pick_request(&config, at))
        .expect("pick")
        .resolve_blocking()
        .expect("resolve")
}

/// [`pick`] on the full draw's general chart.
fn pick_full(r: &mut Renderer, id: ChartId, at: [f32; 2]) -> Option<renderer::PickedData> {
    r.enable_gpu_picking_blocking(renderer::PickingOptions::new())
        .expect("picker");
    let config = r.chart(id).expect("config").config().clone();
    let request = pick_request(&config, at);
    harness::show_for_pick(r, id, &request);
    r.chart_mut(id)
        .expect("pick")
        .pick_data(request)
        .expect("pick")
        .resolve_blocking()
        .expect("resolve")
}

fn pick_request(config: &renderer::Config, at: [f32; 2]) -> renderer::GpuPickRequest {
    renderer::GpuPickRequest::new(at, config.chart_area.0, 1.0, 3.0)
}

fn picked_index(picked: &Option<renderer::PickedData>) -> Option<usize> {
    match picked {
        Some(renderer::PickedData::Point {
            point_index,
            series_id,
            ..
        }) if series_id == "m" => Some(*point_index),
        _ => None,
    }
}

/// A pick reports the logical sample index of the kept point it lands on,
/// without the source: in a sparse view every sample, as the full draw's
/// pick reports it, in a dense view the column's extremes;
/// `MonotonicChartRef::kept_point` reads that point back. Off the line nothing is
/// picked. The point pick agrees.
#[test]
fn a_pick_reports_the_logical_index_of_a_kept_point() {
    // Sparse: 100 samples about 4 px apart, every one kept.
    let sparse: Vec<f64> = (0..100).map(|i| signal(i * 600)).collect();
    let config = bare_config(600, 300, (0.0, 99.0), (-1.6, 1.6));
    let mut p = pair(config.clone(), &sparse, 0.0, 1.0, 1.0);
    for i in [10usize, 33, 77] {
        let at = pixel_of(&config, i as f64, sparse[i]);
        let full = match pick_full(&mut p.r, p.full, at) {
            Some(renderer::PickedData::Point { point_index, .. }) => Some(point_index),
            _ => None,
        };
        assert_eq!(
            picked_index(&pick(&mut p.r, p.monotonic, at)),
            Some(i),
            "sample {i}"
        );
        assert_eq!(full, Some(i), "the full draw picks the same sample");
    }
    let (mut r, id) = (p.r, p.monotonic);
    for i in [10usize, 33, 77] {
        let at = pixel_of(&config, i as f64, sparse[i]);
        assert_eq!(
            r.monotonic_chart_ref(id)
                .expect("kept")
                .kept_point("m", i)
                .expect("kept"),
            Some((i as f64, sparse[i]))
        );
        let point = r
            .monotonic_chart(id)
            .expect("chart")
            .pick(pick_request(&config, at))
            .expect("point pick")
            .resolve_blocking()
            .expect("resolve");
        assert_eq!(point.map(|p| p.point_index), Some(i));
    }
    let empty = pixel_of(&config, 50.0, 1.55);
    assert_eq!(pick(&mut r, id, empty), None, "off the line");

    // Dense: the highest sample of the whole window is a kept extreme.
    let dense = signal_values(0..100_000);
    let (mut r, id) = single(&dense);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let (top, _) =
        dense.iter().enumerate().fold(
            (0, f64::MIN),
            |(bi, bv), (i, &v)| if v > bv { (i, v) } else { (bi, bv) },
        );
    let at = pixel_of(&config, top as f64, dense[top]);
    let index = picked_index(&pick(&mut r, id, at)).expect("a kept point is picked");
    let (x, y) = r
        .monotonic_chart_ref(id)
        .expect("kept")
        .kept_point("m", index)
        .expect("kept")
        .expect("the picked index is kept");
    assert_eq!((x, y), (index as f64, dense[index]));
    let px = pixel_of(&config, x, y);
    assert!(
        (px[0] - at[0]).abs() <= 3.5 && (px[1] - at[1]).abs() <= 3.5,
        "the picked point lies under the cursor"
    );
    assert_eq!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("m", top + 1)
            .expect("kept"),
        None
    );
}

fn select(r: &mut Renderer, id: MonotonicChartId, index: Option<usize>) {
    let mut config = r.monotonic_chart_ref(id).expect("config").config().clone();
    config.picked_data = index.map(|point_index| {
        renderer::DataSelectionsConfig::empty()
            .with_visible(true)
            .with_refs(vec![renderer::PickedDataRef::Point {
                series_id: "m".into(),
                source_id: None,
                point_index,
            }])
    });
    edit(r, id, config).expect("select");
}

/// A selected kept point is ringed at its place; a sample the envelope does
/// not keep has no highlight. Selecting needs no source.
#[test]
fn the_picked_highlight_rings_the_kept_point() {
    let values = signal_values(0..1_000);
    let (mut r, id) = single(&values);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let plain = export(&mut r, id, 1.0).expect("plain");
    select(&mut r, id, Some(400));
    assert!(needs(&r, id).is_empty());
    let ringed = export(&mut r, id, 1.0).expect("ringed");
    let at = pixel_of(&config, 400.0, values[400]);
    let changed: Vec<(u32, u32)> = (0..plain.height)
        .flat_map(|y| (0..plain.width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = ((y * plain.width + x) * 4) as usize;
            plain.rgba[i..i + 4] != ringed.rgba[i..i + 4]
        })
        .collect();
    assert!(!changed.is_empty(), "the ring is drawn");
    assert!(
        changed
            .iter()
            .all(|&(x, y)| (x as f32 - at[0]).abs() < 12.0 && (y as f32 - at[1]).abs() < 12.0),
        "the ring is at the kept point"
    );
    // Dense: a sample the envelope drops has nothing to ring.
    let dense = signal_values(0..100_000);
    let (mut r, id) = single(&dense);
    let plain = export(&mut r, id, 1.0).expect("plain");
    let dropped = (0..dense.len())
        .find(|&i| {
            r.monotonic_chart_ref(id)
                .expect("kept")
                .kept_point("m", i)
                .expect("kept")
                .is_none()
        })
        .expect("a dense view drops samples");
    select(&mut r, id, Some(dropped));
    assert_identical(
        &export(&mut r, id, 1.0).expect("none"),
        &plain,
        "dropped sample",
    );
}

/// `ChartMut::step_selection` walks a monotonic selection over the kept points
/// in x order and across the chart's monotonic series; other selections
/// step as `Config::step_selection` steps them.
#[test]
fn step_selection_walks_the_kept_points() {
    let values = signal_values(0..100_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let series = vec![
        SeriesConfig::monotonic_line("m", "g", 0).color(BLUE),
        SeriesConfig::monotonic_line("n", "g", 1).color(Color::BLACK),
    ];
    let id = r.register_monotonic_chart(config, series).expect("chart");
    let shifted: Vec<f64> = values.iter().map(|v| -v).collect();
    let channels = [values.as_slice(), shifted.as_slice()];
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &channels),
            MonotonicRange::X {
                min: 0.0,
                max: 99_999.0,
            },
        )
        .expect("set");
    let kept: Vec<usize> = (0..values.len())
        .filter(|&i| {
            r.monotonic_chart_ref(id)
                .expect("kept")
                .kept_point("m", i)
                .expect("kept")
                .is_some()
        })
        .collect();
    select(&mut r, id, Some(kept[10]));
    let selected = |r: &Renderer| match r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .picked_data
        .as_ref()
        .and_then(|s| s.refs.first())
    {
        Some(renderer::PickedDataRef::Point {
            series_id,
            point_index,
            ..
        }) => (series_id.clone(), *point_index),
        other => panic!("not a point: {other:?}"),
    };
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(1, 0)
            .expect("step")
    );
    assert_eq!(selected(&r), ("m".to_string(), kept[11]));
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(-3, 0)
            .expect("step")
    );
    assert_eq!(selected(&r), ("m".to_string(), kept[8]));
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(0, 1)
            .expect("step across")
    );
    let (series, index) = selected(&r);
    assert_eq!(series, "n");
    assert!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("n", index)
            .expect("kept")
            .is_some()
    );
    assert!(
        !r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(0, 1)
            .expect("last series")
    );
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(-1_000_000, 0)
            .expect("to the first")
    );
    assert!(
        !r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(-1, 0)
            .expect("clamped")
    );
}

/// The legend lists a monotonic series as its line, in its colour.
#[test]
fn the_legend_draws_the_series_line() {
    let values = signal_values(0..10_000);
    let mut r = renderer();
    let mut config = bare_config(600, 300, (0.0, 9_999.0), (-1.6, 1.6));
    config.left_y.max = 40.0;
    let series = vec![
        SeriesConfig::monotonic_line("m", "g", 0)
            .color(Color::from_rgb8(230, 20, 20))
            .label("channel 0"),
    ];
    config.legend.visible = true;
    renderer::config::append_legend_entry(
        &mut config.legend.content,
        renderer::config::series_symbol_segments(&series[0], None),
        "channel 0",
    );
    let id = r.register_monotonic_chart(config, series).expect("chart");
    set(&mut r, id, &values, 0.0, 1.0);
    let image = export(&mut r, id, 1.0).expect("export");
    // The data stays below y = 2 of 40: the red in the upper band is the
    // legend's line swatch.
    let area = r
        .monotonic_chart_ref(id)
        .expect("c")
        .config()
        .data_area()
        .expect("area")
        .0;
    let red = (area.y..area.y + area.height / 3).any(|y| {
        (area.x..area.x + area.width).any(|x| {
            let i = ((y * image.width + x) * 4) as usize;
            image.rgba[i] > 180 && image.rgba[i + 1] < 90 && image.rgba[i + 3] > 200
        })
    });
    assert!(red, "the legend swatch is drawn in the series colour");
}

/// A monotonic series on an overlay layer is drawn against the overlay's y
/// axis, and in a subplot at the subplot's own x range and width: sparse
/// views, so each is the full draw's byte for byte. A slide moves the
/// subplot's own x axis.
#[test]
fn overlays_and_subplots_draw_their_envelopes() {
    let values = signal_values(0..1_200);
    let mut r = renderer();
    upload_full(&mut r, &values, 0.0, 1.0);
    let overlaid = |mut config: renderer::Config, series: &str| {
        let mut overlay = renderer::OverlayLayer::default();
        overlay.y_axis.min = -3.0;
        overlay.y_axis.max = 2.0;
        overlay.series = vec![series.into()];
        config.overlays.push(overlay);
        config
    };
    let config = bare_config(600, 300, (0.0, 1_199.0), (-1.6, 1.6));
    let full = r
        .register_chart(overlaid(config.clone(), "full"), vec![full_series(1.0)])
        .expect("full");
    let monotonic = r
        .register_monotonic_chart(overlaid(config.clone(), "m"), vec![monotonic_series(1.0)])
        .expect("monotonic");
    set(&mut r, monotonic, &values, 0.0, 1.0);
    assert_stroke_within_full(
        &export(&mut r, full, 1.0).expect("full"),
        &export(&mut r, monotonic, 1.0).expect("monotonic"),
        "overlay",
    );

    let subplotted = |series: &str| {
        let mut parent = bare_config(600, 300, (0.0, 1.0), (0.0, 1.0));
        let mut sub = bare_config(400, 200, (100.0, 900.0), (-1.6, 1.6));
        sub.chart_area.0.y = 300;
        parent.subplots = vec![
            renderer::Subplot::new(sub, &[])
                .with_series(vec![series.into()])
                .with_text_scale(Default::default()),
        ];
        parent
    };
    let full = r
        .register_chart(subplotted("full"), vec![full_series(1.0)])
        .expect("full");
    let monotonic = r
        .register_monotonic_chart(subplotted("m2"), vec![named_monotonic("m2", 1.0)])
        .expect("monotonic");
    // The source ends at the window's end, as a sliding host's does.
    set_range(
        &mut r,
        monotonic,
        &values[..901],
        0.0,
        1.0,
        MonotonicRange::X {
            min: 100.0,
            max: 900.0,
        },
    )
    .expect("subplot");
    fn document(r: &mut Renderer, id: impl Exported) -> RasterImage {
        r.export_rgba(id.source(), ExportOptions::document(1.0))
            .block_on()
            .expect("document")
    }
    upload_full(&mut r, &values[..901], 0.0, 1.0);
    assert_stroke_within_full(
        &document(&mut r, full),
        &document(&mut r, monotonic),
        "subplot",
    );
    let piece = [&values[901..951]];
    r.monotonic_chart(monotonic)
        .expect("monotonic chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &piece),
            MonotonicAppend::new(true),
        )
        .expect("slide");
    let stored = r.monotonic_chart_ref(monotonic).expect("config").config();
    assert_eq!(
        (
            stored.subplots[0].config.bottom_x.min,
            stored.subplots[0].config.bottom_x.max
        ),
        (150.0, 950.0),
        "the slide moves the subplot's x axis"
    );
    assert_eq!((stored.bottom_x.min, stored.bottom_x.max), (0.0, 1.0));
    assert!(needs(&r, monotonic).is_empty());
}

/// The document names the group and channel; a round trip through JSON is
/// byte-identical and draws the same image once its source is supplied.
#[cfg(feature = "serde")]
#[test]
fn a_document_round_trip_draws_the_same_image() {
    let values = signal_values(0..20_000);
    let (mut r, id) = single(&values);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let series = r.monotonic_chart_ref(id).expect("series").series().to_vec();
    let config_json = serde_json::to_string(&config).expect("config json");
    let series_json = serde_json::to_string(&series).expect("series json");
    assert!(series_json.contains("\"MonotonicLine\""));
    assert!(series_json.contains("\"group\":\"g\""));
    let config_back: renderer::Config = serde_json::from_str(&config_json).expect("config");
    let series_back: Vec<SeriesConfig> = serde_json::from_str(&series_json).expect("series");
    assert_eq!(
        serde_json::to_string(&config_back).expect("json"),
        config_json
    );
    assert_eq!(
        serde_json::to_string(&series_back).expect("json"),
        series_json
    );
    assert_eq!(series_back, series);
    assert_identical(
        &fresh_image(&config_back, &series_back, &values),
        &export(&mut r, id, 1.0).expect("export"),
        "round trip",
    );
}

/// An edit of a series' group or channel leaves it needing its source; a
/// series removed from the chart takes its envelope columns with the next
/// full call, and a removed chart takes them at once. Envelope columns are
/// the renderer's: a host cannot write or remove them, and a series cannot
/// take a column it does not own.
#[test]
fn series_edits_and_column_ownership() {
    let values = signal_values(0..20_000);
    let (mut r, id) = single(&values);
    // A channel the group's data does not have is refused; once a full
    // call supplies it, the channel edit is a plain call.
    let other = vec![SeriesConfig::monotonic_line("m", "g", 1).color(BLUE)];
    let no_channel = |result: Result<(), FiggyError>| {
        matches!(
            result,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicChannel {
                    channel: 1,
                    channels: 1
                },
                ..
            })
        )
    };
    assert!(no_channel(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_series(other.clone())
    ));
    let two = [values.as_slice(), values.as_slice()];
    let range = x_range(&r, id);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &MonotonicSlices::new(0.0, 1.0, &two), range)
        .expect("two channels");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_series(other)
        .expect("channel 1");
    assert!(needs(&r, id).is_empty());
    // A host cannot write or remove an envelope column.
    assert!(matches!(
        r.upsert_column("m.monotonic.x", &vec![0.0, 1.0]),
        Err(FiggyError::ReservedColumnId { .. })
    ));
    assert!(matches!(
        r.remove_column("m.monotonic.y"),
        Err(FiggyError::ReservedColumnId { .. })
    ));
    // A series whose envelope columns are a host's columns is refused.
    r.add_column("taken.x", &vec![0.0, 1.0])
        .expect("host column");
    let mut taken = SeriesConfig::monotonic_line("t", "h", 0);
    taken.x_column = "taken.x".into();
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let other = r
        .register_monotonic_chart(config, vec![taken])
        .expect("chart");
    assert!(matches!(
        r.monotonic_chart(other)
            .expect("monotonic chart")
            .set_monotonic(
                "h",
                &MonotonicSlices::new(0.0, 1.0, &[values.as_slice()]),
                MonotonicRange::Autoscale
            ),
        Err(FiggyError::InvalidSeriesConfig {
            kind: renderer::RuleKind::MonotonicColumnTaken { .. },
            ..
        })
    ));
    // No series of the chart names the group.
    assert!(matches!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic(
                "nobody",
                &MonotonicSlices::new(0.0, 1.0, &[values.as_slice()]),
                MonotonicRange::Autoscale
            ),
        Err(FiggyError::UnknownMonotonicGroup { .. })
    ));
    // An append before any full call.
    assert!(matches!(
        r.monotonic_chart(other)
            .expect("monotonic chart")
            .append_monotonic(
                "h",
                &MonotonicSlices::new(0.0, 1.0, &[values.as_slice()]),
                MonotonicAppend::new(false)
            ),
        Err(FiggyError::Monotonic {
            error: renderer::MonotonicError::NotBuilt,
            ..
        })
    ));
    // Removing the series and calling again frees its columns; removing
    // the chart frees the rest.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_series(vec![SeriesConfig::monotonic_line("k", "g", 0)])
        .expect("replace");
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &[values.as_slice()]),
            MonotonicRange::Autoscale,
        )
        .expect("set");
    let ids: Vec<String> = r.logical_column_ids().map(str::to_owned).collect();
    assert!(!ids.iter().any(|c| c.starts_with("m.monotonic")));
    assert!(ids.iter().any(|c| c == "k.monotonic.x"));
    r.monotonic_chart(id)
        .expect("chart")
        .remove()
        .expect("remove");
    assert!(!r.logical_column_ids().any(|c| c.starts_with("k.monotonic")));
}

/// No count limit (rule 10, M7): 300 channels of one interleaved buffer,
/// one series each, past every bound a series cache has (256), each drawn
/// at its own level.
#[test]
fn three_hundred_channels_draw_as_three_hundred_series() {
    let channels = 300;
    let n = 4_000;
    let stride = channels + 1;
    let mut frames = vec![0.0f64; n * stride];
    for i in 0..n {
        for c in 0..channels {
            frames[i * stride + c + 1] = c as f64 + 0.3 * signal(i);
        }
    }
    let columns: Vec<usize> = (1..=channels).collect();
    let source = MonotonicInterleaved::new(0.0, 1.0, &frames, stride, &columns).expect("source");
    let mut r = renderer();
    let config = bare_config(600, 900, (0.0, (n - 1) as f64), (-1.0, channels as f64));
    let series: Vec<SeriesConfig> = (0..channels)
        .map(|c| SeriesConfig::monotonic_line(format!("c{c}"), "g", c).color(BLUE))
        .collect();
    let id = r.register_monotonic_chart(config, series).expect("chart");
    let range = x_range(&r, id);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &source, range)
        .expect("set");
    assert!(
        r.monotonic_chart_ref(id)
            .expect("needs")
            .needs_source()
            .expect("needs")
            .is_empty()
    );
    let image = export(&mut r, id, 1.0).expect("export");
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    for c in [0usize, 128, 255, 256, 299] {
        let [x, y] = pixel_of(&config, 2_000.0, c as f64 + 0.3 * signal(2_000));
        let near = (y as u32 - 2..=y as u32 + 2)
            .any(|yy| painted(&image, x as u32, yy) || painted(&image, x as u32 + 1, yy));
        assert!(near, "channel {c} is drawn");
    }
}

/// Two groups sampled on different grids, one on the base layer and one on
/// an overlay with an X axis of its own (#283): each group's full call,
/// slide and Autoscale move only its own X axis, so neither needs the
/// other's source, and the chart draws what a fresh renderer draws after one
/// full call per group at the same ranges.
#[test]
fn groups_on_an_overlay_with_its_own_x_zoom_and_slide_independently() {
    let a = signal_values(0..10_000);
    let b: Vec<f64> = (0..4_000).map(|i| 0.5 * signal(i * 3)).collect();
    let (ca, cb) = ([a.as_slice()], [b.as_slice()]);
    let (sa, sb) = (
        MonotonicSlices::new(0.0, 1.0, &ca),
        MonotonicSlices::new(0.0, 2.5, &cb),
    );
    let mut config = bare_config(600, 300, (0.0, 10_000.0), (-2.0, 2.0));
    config.overlays.push(
        renderer::OverlayLayer::new()
            .with_link_x(false)
            .with_series(vec!["o".to_string()]),
    );
    config.overlays[0].x_axis.min = 0.0;
    config.overlays[0].x_axis.max = 10_000.0;
    config.overlays[0].x_axis.out_margin = 30.0;
    config.overlays[0].y_axis.min = -2.0;
    config.overlays[0].y_axis.max = 2.0;
    let series = vec![
        SeriesConfig::monotonic_line("m", "g", 0).color(BLUE),
        SeriesConfig::monotonic_line("o", "h", 0).color(BLUE),
    ];
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config.clone(), series.clone())
        .expect("chart");
    let mut chart = r.monotonic_chart(id).expect("monotonic chart");
    chart
        .set_monotonic(
            "g",
            &sa,
            MonotonicRange::X {
                min: 0.0,
                max: 10_000.0,
            },
        )
        .expect("base group");
    chart
        .set_monotonic(
            "h",
            &sb,
            MonotonicRange::X {
                min: 0.0,
                max: 10_000.0,
            },
        )
        .expect("overlay group");
    // Each zoom moves its own axis only and needs only its own source.
    chart
        .set_monotonic(
            "g",
            &sa,
            MonotonicRange::X {
                min: 0.0,
                max: 5_000.0,
            },
        )
        .expect("base zoom");
    // The overlay's window ends where its samples do, as a sliding host's
    // does.
    let end = (b.len() - 1) as f64 * 2.5;
    chart
        .set_monotonic(
            "h",
            &sb,
            MonotonicRange::X {
                min: 6_000.0,
                max: end,
            },
        )
        .expect("overlay zoom");
    let fitted = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!((fitted.bottom_x.min, fitted.bottom_x.max), (0.0, 5_000.0));
    let own = &fitted.overlays[0].x_axis;
    assert_eq!((own.min, own.max), (6_000.0, end));
    // A slide of one group needs only its own new samples.
    let tail = [&b[..200]];
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "h",
            &MonotonicSlices::new(0.0, 2.5, &tail),
            MonotonicAppend::new(true),
        )
        .expect("overlay slide");
    let slid = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_eq!((slid.bottom_x.min, slid.bottom_x.max), (0.0, 5_000.0));
    let own = &slid.overlays[0].x_axis;
    assert_eq!((own.min, own.max), (6_000.0 + 500.0, end + 500.0));
    // Autoscale fits the overlay's own X to its group's grid, with its own
    // tick plan, and leaves the parent's.
    let grown: Vec<f64> = b.iter().chain(&b[..200]).copied().collect();
    let cg = [grown.as_slice()];
    let sg = MonotonicSlices::new(0.0, 2.5, &cg);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("h", &sg, MonotonicRange::Autoscale)
        .expect("overlay autoscale");
    let auto = r.monotonic_chart_ref(id).expect("config").config().clone();
    let own = &auto.overlays[0].x_axis;
    assert_eq!((own.min, own.max), (0.0, (grown.len() - 1) as f64 * 2.5));
    assert_eq!((auto.bottom_x.min, auto.bottom_x.max), (0.0, 5_000.0));
    // The image is what one full call per group draws at these ranges.
    let mut fresh = renderer();
    let plain = fresh
        .register_monotonic_chart(auto.clone(), series)
        .expect("fresh");
    let mut chart = fresh.monotonic_chart(plain).expect("monotonic chart");
    chart
        .set_monotonic(
            "g",
            &sa,
            MonotonicRange::X {
                min: 0.0,
                max: 5_000.0,
            },
        )
        .expect("fresh base");
    chart
        .set_monotonic(
            "h",
            &sg,
            MonotonicRange::X {
                min: own.min,
                max: own.max,
            },
        )
        .expect("fresh overlay");
    let document = |r: &mut Renderer, id: MonotonicChartId| {
        r.export_rgba(id.source(), ExportOptions::document(1.0))
            .block_on()
            .expect("export")
    };
    assert_identical(
        &document(&mut r, id),
        &document(&mut fresh, plain),
        "groups on an overlay with its own x",
    );
}

/// Autoscale fits each y axis to every monotonic series drawn on it, of any
/// group (#283): a group on an overlay with its own x axis that follows the
/// parent's y axis (`link_y`) shares `left_y` with the base group, so an
/// Autoscale of either keeps both in view, and the other group is not
/// reduced again (its x axis did not move).
#[test]
fn autoscale_keeps_every_group_on_a_shared_y_axis_in_view() {
    let low: Vec<f64> = (0..8_000).map(|i| -1.0 + (i % 9) as f64 * 0.25).collect();
    let high: Vec<f64> = (0..3_000).map(|i| 5.0 + (i % 5) as f64 * 0.25).collect();
    let (cl, ch) = ([low.as_slice()], [high.as_slice()]);
    let (sl, sh) = (
        MonotonicSlices::new(0.0, 1.0, &cl),
        MonotonicSlices::new(0.0, 3.0, &ch),
    );
    let mut config = bare_config(600, 300, (0.0, 8_000.0), (-9.0, 9.0));
    config.overlays.push(
        renderer::OverlayLayer::new()
            .with_link_x(false)
            .with_link_y(true)
            .with_series(vec!["o".to_string()]),
    );
    config.overlays[0].x_axis.max = 9_000.0;
    let series = vec![
        SeriesConfig::monotonic_line("m", "g", 0).color(BLUE),
        SeriesConfig::monotonic_line("o", "h", 0).color(BLUE),
    ];
    let mut r = renderer();
    let id = r.register_monotonic_chart(config, series).expect("chart");
    let mut chart = r.monotonic_chart(id).expect("monotonic chart");
    chart
        .set_monotonic("g", &sl, MonotonicRange::Autoscale)
        .expect("base group");
    chart
        .set_monotonic("h", &sh, MonotonicRange::Autoscale)
        .expect("overlay group");
    let y = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .left_y
        .clone();
    assert!(y.min < -1.0 && y.max > 6.0, "both groups in view: {y:?}");
    // The other order fits the same axis.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic("g", &sl, MonotonicRange::Autoscale)
        .expect("base group again");
    let again = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .left_y
        .clone();
    assert_eq!((again.min, again.max), (y.min, y.max));
    // The overlay's own x is its group's grid; the parent's, the base's.
    let config = r.monotonic_chart_ref(id).expect("config").config();
    assert_eq!(config.overlays[0].x_axis.max, 2_999.0 * 3.0);
    assert_eq!(config.bottom_x.max, 7_999.0);
}

/// A monotonic chart has no docked tracks (#647): a track's frame follows
/// its parent's plot, which only the chart's own calls may move (M4).
#[test]
fn a_monotonic_chart_refuses_a_docked_track() {
    let mut r = renderer();
    let mut config = bare_config(320, 200, (0.0, 1.0), (0.0, 1.0));
    let track = bare_config(320, 200, (0.0, 1.0), (0.0, 1.0));
    config.subplots.push(renderer::Subplot::docked(
        track,
        renderer::CellRef::Parent,
        renderer::DockSide::Top,
        24.0,
    ));
    assert!(matches!(
        r.register_monotonic_chart(config, vec![monotonic_series(1.0)]),
        Err(FiggyError::InvalidConfig {
            kind: renderer::RuleKind::SubplotDockMonotonic,
            ..
        })
    ));
}

/// A monotonic chart takes no Feynman series (#468): registration and a
/// series replacement refuse one, and the chart keeps its series.
#[test]
fn a_monotonic_chart_refuses_a_feynman_series() {
    use renderer::{FeynmanSeries, FeynmanVertex, ParticleLine, Propagator, VertexRole};
    let diagram = SeriesConfig::new(
        "d",
        String::new(),
        String::new(),
        renderer::DataRenderType::Feynman(
            FeynmanSeries::new()
                .with_vertices(vec![
                    FeynmanVertex::new("a", VertexRole::Incoming),
                    FeynmanVertex::new("b", VertexRole::Outgoing),
                ])
                .with_propagators(vec![Propagator::new("p", "a", "b", ParticleLine::Photon)]),
        ),
    );
    let refused = |result: Result<(), FiggyError>| {
        matches!(
            result,
            Err(FiggyError::InvalidSeriesConfig {
                ref series_id,
                kind: renderer::RuleKind::MonotonicFeynman,
            }) if series_id == "d"
        )
    };
    let mut r = renderer();
    let config = bare_config(320, 200, (0.0, 1.0), (0.0, 1.0));
    assert!(refused(
        r.register_monotonic_chart(config.clone(), vec![monotonic_series(1.0), diagram.clone()])
            .map(|_| ())
    ));
    let id = r
        .register_monotonic_chart(config.clone(), vec![monotonic_series(1.0)])
        .expect("monotonic chart");
    assert!(refused(
        r.monotonic_chart(id)
            .expect("chart")
            .set_series(vec![monotonic_series(1.0), diagram.clone()])
    ));
    assert_eq!(r.monotonic_chart_ref(id).expect("series").series().len(), 1);
    // The general chart takes it.
    r.register_chart(config, vec![diagram])
        .expect("general chart");
}

// ---------------------------------------------------------------------------
// Refused calls leave no state (#469)
// ---------------------------------------------------------------------------

/// A chart with series `a` (group `ga`) and `b` (group `gb`), both on the
/// chart's x axis, each after one full call on `values` at x range
/// `0..len - 1`.
fn two_groups(values: &[f64]) -> (Renderer, MonotonicChartId) {
    let mut r = renderer();
    let last = (values.len() - 1) as f64;
    let config = bare_config(600, 300, (0.0, last), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(
            config,
            vec![
                SeriesConfig::monotonic_line("a", "ga", 0)
                    .color(BLUE)
                    .width(1.0),
                SeriesConfig::monotonic_line("b", "gb", 0)
                    .color(BLUE)
                    .width(1.0),
            ],
        )
        .expect("chart");
    let channels = [values];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    for group in ["ga", "gb"] {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic(
                group,
                &source,
                MonotonicRange::X {
                    min: 0.0,
                    max: last,
                },
            )
            .expect("set_monotonic");
    }
    (r, id)
}

fn all_needs(r: &Renderer, id: MonotonicChartId) -> Vec<renderer::MonotonicSourceNeed> {
    r.monotonic_chart_ref(id)
        .expect("needs_source")
        .needs_source()
        .expect("needs_source")
}

fn column_ids(r: &Renderer) -> Vec<String> {
    let mut ids: Vec<String> = r.logical_column_ids().map(str::to_owned).collect();
    ids.sort();
    ids
}

/// An export at another mapping that fails at its second group, for each
/// reason it can fail there (no source, a channel the source lacks, a
/// refused reduction, a transient column id already taken), removes the
/// first group's transient columns and group: the columns, the groups a
/// chart needs sources for and the screen image are as before, and a retry
/// with every source succeeds, as PNG, blocking PNG and SVG.
#[test]
fn a_failed_rescaled_export_leaves_no_transient_state() {
    let values = signal_values(0..20_000);
    let (mut r, id) = two_groups(&values);
    let columns = column_ids(&r);
    let screen = export(&mut r, id, 1.0).expect("1x");
    let channels = [values.as_slice()];
    let good = MonotonicSlices::new(0.0, 1.0, &channels);
    let no_channels: [&[f64]; 0] = [];
    let empty = MonotonicSlices::new(0.0, 1.0, &no_channels);
    let bad_grid = MonotonicSlices::new(0.0, f64::NAN, &channels);
    let check = |r: &mut Renderer, what: &str| {
        assert_eq!(column_ids(r), columns, "{what}: transient columns left");
        assert!(all_needs(r, id).is_empty(), "{what}: a group left behind");
        assert_identical(&export(r, id, 1.0).expect("1x"), &screen, what);
    };
    let only_a = [MonotonicGroupRef::new("ga", &good)];
    let missing = r
        .export_rgba(
            ExportSource::Monotonic {
                chart: id,
                monotonic: &only_a,
            },
            ExportOptions::panel(2.0),
        )
        .block_on();
    assert!(
        matches!(
            &missing,
            Err(FiggyError::MonotonicSourceRequired { series_id, .. }) if series_id == "b"
        ),
        "{:?}",
        missing.err()
    );
    check(&mut r, "missing source");
    let no_channel = [
        MonotonicGroupRef::new("ga", &good),
        MonotonicGroupRef::new("gb", &empty),
    ];
    let channel = r
        .export_rgba(
            ExportSource::Monotonic {
                chart: id,
                monotonic: &no_channel,
            },
            ExportOptions::panel(2.0),
        )
        .block_on();
    assert!(
        matches!(
            &channel,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicChannel { .. },
                ..
            })
        ),
        "{:?}",
        channel.err()
    );
    check(&mut r, "missing channel");
    let refused = [
        MonotonicGroupRef::new("ga", &good),
        MonotonicGroupRef::new("gb", &bad_grid),
    ];
    let reduction = r
        .export_rgba(
            ExportSource::Monotonic {
                chart: id,
                monotonic: &refused,
            },
            ExportOptions::panel(2.0),
        )
        .block_on();
    assert!(
        matches!(&reduction, Err(FiggyError::Monotonic { group, .. }) if group == "gb"),
        "{:?}",
        reduction.err()
    );
    check(&mut r, "refused reduction");
    // A host column under the second series' transient id.
    r.add_column("b.monotonic.y\u{1}export", &vec![0.0, 1.0])
        .expect("host column");
    let both = [
        MonotonicGroupRef::new("ga", &good),
        MonotonicGroupRef::new("gb", &good),
    ];
    let with = ExportSource::Monotonic {
        chart: id,
        monotonic: &both,
    };
    let taken = r.export_rgba(with, ExportOptions::panel(2.0)).block_on();
    assert!(
        matches!(
            &taken,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicColumnTaken { .. },
                ..
            })
        ),
        "{:?}",
        taken.err()
    );
    r.remove_column("b.monotonic.y\u{1}export")
        .expect("host column removed");
    check(&mut r, "taken column id");
    // The blocking and vector twins clean up the same way.
    #[cfg(not(target_arch = "wasm32"))]
    {
        let only_a = ExportSource::Monotonic {
            chart: id,
            monotonic: &only_a,
        };
        assert!(
            r.export_rgba_blocking(only_a, ExportOptions::panel(2.0))
                .is_err()
        );
        check(&mut r, "blocking png");
        assert!(
            r.export_svg_blocking(only_a, ExportOptions::document(2.0))
                .is_err()
        );
        check(&mut r, "blocking svg");
    }
    assert!(
        r.export_svg(
            ExportSource::Monotonic {
                chart: id,
                monotonic: &only_a,
            },
            ExportOptions::document(2.0)
        )
        .block_on()
        .is_err()
    );
    check(&mut r, "svg");
    // Every source lent: the retry succeeds, and leaves nothing either.
    let image = export_with(&mut r, id, 2.0, &both);
    assert_eq!((image.width, image.height), (1200, 600));
    #[cfg(not(target_arch = "wasm32"))]
    r.export_png_blocking(with, ExportOptions::panel(2.0))
        .expect("blocking retry");
    r.export_svg(with, ExportOptions::document(2.0))
        .block_on()
        .expect("svg retry");
    check(&mut r, "retries");
}

/// A sliding append of `ga` moves the x axis `gb` is drawn on too, so it is
/// refused, and the refusal changes nothing: the document, the envelope
/// (no point of the refused samples is kept), the image, the sources the
/// chart needs and its picks are as before. A non-sliding append and a
/// slide of both groups' axes through full calls still work after it.
#[test]
fn a_refused_sliding_append_changes_nothing() {
    let values = signal_values(0..200);
    let (mut r, id) = two_groups(&values);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let series = r.monotonic_chart_ref(id).expect("series").series().to_vec();
    let image = export(&mut r, id, 1.0).expect("before");
    assert!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("a", 199)
            .expect("kept")
            .is_some()
    );
    let fresh = signal_values(200..210);
    let channels = [fresh.as_slice()];
    let refused = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "ga",
            &MonotonicSlices::new(0.0, 1.0, &channels),
            MonotonicAppend::new(true),
        );
    assert!(
        matches!(
            &refused,
            Err(FiggyError::MonotonicSourceRequired {
                series_id,
                change: MappingChange::XRange,
            }) if series_id == "b"
        ),
        "{refused:?}"
    );
    assert_eq!(r.monotonic_chart_ref(id).expect("config").config(), &config);
    assert_eq!(
        r.monotonic_chart_ref(id).expect("series").series(),
        series.as_slice()
    );
    for index in 200..210 {
        assert_eq!(
            r.monotonic_chart_ref(id)
                .expect("kept")
                .kept_point("a", index)
                .expect("kept"),
            None,
            "refused sample {index} is kept"
        );
    }
    assert!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("a", 199)
            .expect("kept")
            .is_some()
    );
    assert!(all_needs(&r, id).is_empty());
    assert_identical(&export(&mut r, id, 1.0).expect("after"), &image, "refused");
    let chart = renderer::Chart::new(config.clone());
    let mut view = r
        .create_chart_view(&chart, config.chart_area.0, renderer::ViewOptions::new())
        .expect("view");
    r.prepare_monotonic(&mut [renderer::MonotonicChartDrawItem {
        chart: id,
        view: &mut view,
    }])
    .expect("prepare after the refusal");
    pick_middle(&mut r, id).expect("pick after the refusal");
    // The same append without sliding keeps the axis, so it is accepted.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "ga",
            &MonotonicSlices::new(0.0, 1.0, &channels),
            MonotonicAppend::new(false),
        )
        .expect("non-sliding append");
    assert_eq!(r.monotonic_chart_ref(id).expect("config").config(), &config);
    assert!(all_needs(&r, id).is_empty());
    export(&mut r, id, 1.0).expect("after the append");
}

/// An export past the device's texture limit fails with `GpuResourceLimit`
/// before anything is reduced, uploaded or allocated, with every source
/// lent, as a plain chart's export does.
#[test]
fn an_export_past_the_texture_limit_allocates_nothing() {
    let values = signal_values(0..20_000);
    let (mut r, id) = two_groups(&values);
    let channels = [values.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    let both = [
        MonotonicGroupRef::new("ga", &source),
        MonotonicGroupRef::new("gb", &source),
    ];
    let with = ExportSource::Monotonic {
        chart: id,
        monotonic: &both,
    };
    let columns = column_ids(&r);
    // Past any device's texture limit (65536 px wide and more), far past
    // it, and unbounded.
    for scale in [110.0, 3000.0, f32::INFINITY, f32::MAX] {
        r.end_gpu_frame();
        let usage = r.gpu_memory_usage();
        let result = r.export_rgba(with, ExportOptions::panel(scale)).block_on();
        assert!(
            matches!(result, Err(FiggyError::GpuResourceLimit { .. })),
            "scale {scale}: {:?}",
            result.err()
        );
        let after = r.gpu_memory_usage();
        assert_eq!(
            after.live_bytes(),
            usage.live_bytes(),
            "scale {scale}: live"
        );
        assert_eq!(
            after.retired_bytes(),
            usage.retired_bytes(),
            "scale {scale}: retired"
        );
        assert_eq!(column_ids(&r), columns, "scale {scale}: columns");
        #[cfg(not(target_arch = "wasm32"))]
        {
            let blocking = r.export_svg_blocking(with, ExportOptions::document(scale));
            assert!(
                matches!(blocking, Err(FiggyError::GpuResourceLimit { .. })),
                "svg scale {scale}: {:?}",
                blocking.err()
            );
            assert_eq!(r.gpu_memory_usage().live_bytes(), usage.live_bytes());
        }
    }
    assert!(all_needs(&r, id).is_empty());
    export_with(&mut r, id, 2.0, &both);
}

/// An envelope column holds the renderer's reduction, not data (rule 1,
/// M1): no series but its own monotonic series may read it. A general
/// chart's registration, series and state replacement, a column
/// replacement batch, and a monotonic chart's ordinary series are refused
/// with `ReservedColumnId`, leaving everything as it was.
#[test]
fn a_general_series_cannot_read_an_envelope_column() {
    let values = signal_values(0..200);
    let (mut r, id) = single(&values);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let mut general = config.clone();
    general.layout_state = renderer::LayoutState::Fixed;
    let reader = || SeriesConfig::line("h", "m.monotonic.x", "m.monotonic.y").color(BLUE);
    let reserved = |result: Result<(), FiggyError>| matches!(result, Err(FiggyError::ReservedColumnId { ref id }) if id.starts_with("m.monotonic"));
    let charts = r.chart_order().len();
    assert!(reserved(
        r.register_chart(general.clone(), vec![reader()])
            .map(|_| ())
    ));
    assert!(reserved(
        r.register_chart_as_given(general.clone(), vec![reader()])
            .map(|_| ())
    ));
    // Any column of a series, not only x and y.
    r.upsert_column("x", &vec![0.0, 1.0]).expect("x");
    r.upsert_column("y", &vec![0.0, 1.0]).expect("y");
    let mut z_reader = SeriesConfig::line("h", "x", "y").color(BLUE);
    z_reader.z_column = Some("m.monotonic.y".into());
    assert!(reserved(
        r.register_chart(general.clone(), vec![z_reader])
            .map(|_| ())
    ));
    assert_eq!(r.chart_order().len(), charts, "nothing registered");
    let plain = r
        .register_chart(general.clone(), vec![SeriesConfig::line("h", "x", "y")])
        .expect("plain chart");
    assert!(reserved(
        r.chart_mut(plain)
            .and_then(|mut chart| chart.set_series(vec![reader()]))
    ));
    assert!(reserved(r.chart_mut(plain).and_then(|mut chart| {
        chart.set_state(general.clone(), vec![reader()])
    })));
    let batch = r.chart_mut(plain).and_then(|chart| {
        chart.begin_replace_columns::<0, _>([], |_| Ok((general.clone(), vec![reader()])))
    });
    assert!(reserved(batch.map(|_| ())));
    assert_eq!(
        r.chart(plain).expect("series").series()[0].x_column,
        "x",
        "the plain chart keeps its series"
    );
    // A monotonic chart's ordinary series: in the same document the model
    // already refuses a second reader of the series' columns; in another
    // monotonic chart the renderer refuses it.
    assert!(matches!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_series(vec![monotonic_series(1.0), reader()]),
        Err(FiggyError::InvalidSeriesConfig {
            kind: renderer::RuleKind::MonotonicColumnsShared,
            ..
        })
    ));
    assert!(reserved(
        r.register_monotonic_chart(config.clone(), vec![reader()])
            .map(|_| ())
    ));
    let other = r
        .register_monotonic_chart(config, vec![named_monotonic("o", 1.0)])
        .expect("other monotonic chart");
    assert!(reserved(
        r.monotonic_chart(other)
            .expect("monotonic chart")
            .set_series(vec![named_monotonic("o", 1.0), reader()])
    ));
    assert_eq!(r.monotonic_chart_ref(id).expect("series").series().len(), 1);
    assert!(needs(&r, id).is_empty());
    // Once the envelope is gone the id is an ordinary unknown column.
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .remove()
        .expect("remove");
    assert!(matches!(
        r.register_chart(general, vec![reader()]),
        Err(FiggyError::UnknownColumn { .. })
    ));
}

/// A selected sample that slides out of the window stays the document's
/// selection, draws no highlight (the envelope keeps no point for it), and
/// steps to the nearest kept point, the first one the envelope keeps
/// (#469).
#[test]
fn a_slid_out_selection_draws_nothing_and_steps_back_in() {
    let values = signal_values(0..1_000);
    let (mut r, id) = single(&values);
    select(&mut r, id, Some(2));
    // Past the window and the margin the envelope keeps beyond its edge.
    let fresh = signal_values(1_000..1_400);
    let channels = [fresh.as_slice()];
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &channels),
            MonotonicAppend::new(true),
        )
        .expect("slide");
    assert_eq!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("m", 2)
            .expect("kept"),
        None
    );
    {
        let ringed = export(&mut r, id, 1.0).expect("selected");
        select(&mut r, id, None);
        let plain = export(&mut r, id, 1.0).expect("plain");
        assert_identical(&ringed, &plain, "slid-out selection");
        select(&mut r, id, Some(2));
    }
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(1, 0)
            .expect("step")
    );
    let stepped = match r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .picked_data
        .as_ref()
    {
        Some(selection) => match selection.refs.first() {
            Some(renderer::PickedDataRef::Point { point_index, .. }) => *point_index,
            other => panic!("selection {other:?}"),
        },
        None => panic!("no selection"),
    };
    assert!(stepped > 2, "stepped to {stepped}, a kept point");
    assert!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("m", stepped)
            .expect("kept")
            .is_some()
    );
    // The first kept point may lie in the margin beyond the plot's left
    // edge, where its ring is clipped; the image still draws.
    export(&mut r, id, 1.0).expect("stepped");
}

// ---------------------------------------------------------------------------
// #532: a fill to a baseline under the envelope
// ---------------------------------------------------------------------------

/// The fill colour of the filled tests: half-transparent orange, so a pixel
/// the fill paints differs from one the line paints.
const ORANGE: Color = Color {
    r: 0.95,
    g: 0.55,
    b: 0.1,
    a: 0.5,
};

/// [`named_monotonic`] filled to `baseline` in [`ORANGE`].
fn filled_monotonic(id: &str, width: f32, baseline: f64) -> SeriesConfig {
    named_monotonic(id, width)
        .fill_to(baseline)
        .fill_color(ORANGE)
}

/// [`full_series`] filled to `baseline` in [`ORANGE`]: the full-resolution
/// fill, an ordinary line over every sample.
fn filled_full(width: f32, baseline: f64) -> SeriesConfig {
    full_series(width).fill_to(baseline).fill_color(ORANGE)
}

/// [`pair`] with both series filled to `baseline`, after `style` (a theme)
/// has written both documents.
fn filled_pair(
    config: renderer::Config,
    values: &[f64],
    interval: f64,
    baseline: f64,
    style: impl Fn(&mut renderer::Config, &mut [SeriesConfig]),
) -> Pair {
    let mut r = renderer();
    upload_full(&mut r, values, 0.0, interval);
    let (mut full_config, mut full) = (config.clone(), [filled_full(1.0, baseline)]);
    style(&mut full_config, &mut full);
    let (mut monotonic_config, mut monotonic) = (config, [filled_monotonic("m", 1.0, baseline)]);
    style(&mut monotonic_config, &mut monotonic);
    let full = r
        .register_chart(full_config, full.to_vec())
        .expect("full chart");
    let monotonic = r
        .register_monotonic_chart(monotonic_config, monotonic.to_vec())
        .expect("monotonic chart");
    set(&mut r, monotonic, values, 0.0, interval);
    Pair { r, monotonic, full }
}

/// The M2 numbers of one comparison: pixels painted in one image with
/// nothing painted within 1 px in the other (the tolerance, must be 0),
/// the same at 0 px, the pixels that differ at all, and the mean and
/// largest channel difference over the pixels both paint.
struct FillDiff {
    misses_1px: usize,
    misses_0px: usize,
    differing: usize,
    mean: f64,
    max: u8,
}

fn fill_diff(a: &RasterImage, b: &RasterImage) -> FillDiff {
    let (mut sum, mut max, mut count) = (0u64, 0u8, 0u64);
    for (pa, pb) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        if pa[3] > 0 && pb[3] > 0 {
            for (ca, cb) in pa.iter().zip(pb) {
                let d = ca.abs_diff(*cb);
                sum += u64::from(d);
                max = max.max(d);
            }
            count += 4;
        }
    }
    FillDiff {
        misses_1px: misses(a, b, 1),
        misses_0px: misses(a, b, 0),
        differing: differing(a, b),
        mean: sum as f64 / count.max(1) as f64,
        max,
    }
}

/// The M2 check of a fill: the line's tolerance (every pixel either image
/// paints lies within one pixel of a pixel the other paints), with the
/// numbers printed for the record.
fn assert_fill_within_one_pixel(full: &RasterImage, monotonic: &RasterImage, what: &str) {
    let diff = fill_diff(full, monotonic);
    eprintln!(
        "M2 fill {what}: misses(1px)={} misses(0px)={} differing={} of {} mean|d|={:.3} max|d|={}",
        diff.misses_1px,
        diff.misses_0px,
        diff.differing,
        full.width * full.height,
        diff.mean,
        diff.max
    );
    assert_within_one_pixel(full, monotonic, what);
}

/// The plot pixels the fill paints in the fill colour's hue (more red than
/// blue): the fill is drawn, not only the line.
fn fill_pixels(img: &RasterImage) -> usize {
    img.rgba
        .chunks_exact(4)
        .filter(|p| p[3] > 0 && p[0] > p[2].saturating_add(40))
        .count()
}

/// A dense view filled to a baseline below, inside and above the data's
/// range: the envelope fill paints the full-resolution fill's pixels within
/// one pixel (the line's M2 tolerance), at 1x and 2x.
#[test]
fn a_filled_dense_view_paints_within_one_pixel_of_the_full_fill() {
    let values = signal_values(0..200_000);
    let config = bare_config(600, 300, (0.0, 199_999.0), (-1.6, 1.6));
    // Below the data (and off the plot), inside it, above it (on the plot).
    for baseline in [-3.0, 0.2, 1.45] {
        let mut p = filled_pair(config.clone(), &values, 1.0, baseline, |_, _| {});
        for scale in [1.0, 2.0] {
            let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
            assert!(fill_pixels(&monotonic) > 1_000, "the fill is drawn");
            assert_fill_within_one_pixel(
                &full,
                &monotonic,
                &format!("dense, baseline {baseline}, at {scale}x"),
            );
        }
    }
}

/// A sparse view keeps every sample, and the mixed view of 4.5 samples per
/// column turns columns dense and sparse in turn: both fills stay within
/// one pixel of the full fill, and the sparse one is the full fill's but
/// for its stroke's overlaps.
#[test]
fn filled_sparse_and_mixed_views_match_the_full_fill() {
    let values = signal_values(0..1_500);
    let config = bare_config(600, 300, (0.0, 1_499.0), (-1.6, 1.6));
    let mut p = filled_pair(config, &values, 1.0, 0.0, |_, _| {});
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
        assert_fill_within_one_pixel(&full, &monotonic, &format!("sparse at {scale}x"));
        assert_stroke_within_full(&full, &monotonic, &format!("sparse fill at {scale}x"));
    }
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let data_width = config.data_area().expect("area").0.width as usize;
    let n = data_width * 9 / 2;
    let interval = 1.0 / (n - 1) as f64;
    let values = signal_values(0..n);
    let mut p = filled_pair(config, &values, interval, -0.5, |_, _| {});
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, interval);
        assert_fill_within_one_pixel(&full, &monotonic, &format!("mixed at {scale}x"));
    }
}

/// A NaN gap one sample wide is drawn joined, fill included; a gap several
/// columns wide breaks the line and its fill in both draws. Within one
/// pixel of the full fill at 1x and 2x.
#[test]
fn a_filled_view_with_nan_gaps_matches_the_full_fill() {
    let n = 100_000;
    let mut values = signal_values(0..n);
    values[30_017] = f64::NAN;
    for value in &mut values[60_000..62_000] {
        *value = f64::NAN;
    }
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-1.6, 1.6));
    let mut p = filled_pair(config.clone(), &values, 1.0, -1.2, |_, _| {});
    for scale in [1.0, 2.0] {
        let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
        assert_fill_within_one_pixel(&full, &monotonic, &format!("gaps at {scale}x"));
    }
    let area = config.data_area().expect("area").0;
    let column_of = |i: usize| area.x + (i as f64 / (n - 1) as f64 * f64::from(area.width)) as u32;
    let monotonic = export(&mut p.r, p.monotonic, 1.0).expect("export");
    let full = export(&mut p.r, p.full, 1.0).expect("export");
    let inked = |img: &RasterImage, x: u32| {
        (area.y + 2..area.y + area.height - 2).any(|y| painted(img, x, y))
    };
    assert!(
        inked(&monotonic, column_of(30_017)),
        "a sub-pixel gap is filled"
    );
    for img in [&monotonic, &full] {
        assert!(
            !inked(img, column_of(61_000)),
            "a gap several columns wide breaks the fill"
        );
    }
}

/// The fill follows appends and slides as the line does: an envelope built
/// by appends draws its fill as a full call does, byte for byte; slid by
/// whole columns or parts of one, it stays within one pixel of the full
/// fill of the moved window, at 1x and at 2x (the 2x export reduces again
/// from the source).
#[test]
fn a_filled_view_follows_appends_and_slides() {
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let width = config.data_area().expect("area").0.width as usize;
    let window = width * 37;
    let n = window + 40_000;
    let values = signal_values(0..n);
    let mut config = config;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = window as f64;
    let mut p = filled_pair(config.clone(), &values[..window / 2], 1.0, 0.3, |_, _| {});
    // Appends without sliding fill the window up to its right edge.
    let piece = [&values[window / 2..window]];
    p.r.monotonic_chart(p.monotonic)
        .expect("monotonic chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &piece),
            MonotonicAppend::new(false),
        )
        .expect("append");
    let fresh =
        p.r.register_monotonic_chart(config, vec![filled_monotonic("fresh", 1.0, 0.3)])
            .expect("fresh");
    set(&mut p.r, fresh, &values[..window], 0.0, 1.0);
    assert_identical(
        &export(&mut p.r, p.monotonic, 1.0).expect("appended"),
        &export(&mut p.r, fresh, 1.0).expect("full call"),
        "an appended fill against a full call",
    );
    p.r.monotonic_chart(fresh)
        .expect("fresh")
        .remove()
        .expect("remove fresh");
    let mut at = window;
    // One whole column, then parts of columns.
    for k in [37, 1, 13, 1_000, 25_000] {
        let piece = [&values[at..at + k]];
        p.r.monotonic_chart(p.monotonic)
            .expect("monotonic chart")
            .append_monotonic(
                "g",
                &MonotonicSlices::new(0.0, 1.0, &piece),
                MonotonicAppend::new(true),
            )
            .expect("slide");
        at += k;
        let moved = (at - window) as f64;
        let mut config = p.r.chart(p.full).expect("config").config().clone();
        config.bottom_x.min = moved;
        config.bottom_x.max = moved + window as f64;
        p.r.chart_mut(p.full)
            .expect("full range")
            .set_config(config)
            .expect("full range");
        upload_full(&mut p.r, &values[..at], 0.0, 1.0);
        let full = export(&mut p.r, p.full, 1.0).expect("full");
        let slid = export(&mut p.r, p.monotonic, 1.0).expect("slid");
        assert_fill_within_one_pixel(&full, &slid, &format!("slid by {k} samples at 1x"));
        // At 2x the export reduces the slid window again from the source.
        let (full, slid) = p.images(2.0, &values[..at], 0.0, 1.0);
        assert_fill_within_one_pixel(&full, &slid, &format!("slid by {k} samples at 2x"));
    }
}

/// A fill follows `resize` and `fit_layout` as the line does: the image
/// is what a fresh renderer draws at the new layout.
#[test]
fn a_filled_view_follows_resize_and_fit_layout() {
    let values = signal_values(0..100_000);
    let mut r = renderer();
    let mut config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    config.left_y.out_margin = 2.0;
    let series = [filled_monotonic("m", 1.0, 0.0)];
    let id = r
        .register_monotonic_chart(config.clone(), series.to_vec())
        .expect("chart");
    set(&mut r, id, &values, 0.0, 1.0);
    let narrower = Rect {
        width: 500,
        ..config.chart_area.0
    };
    lent(&values, |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, groups)
    })
    .expect("resize");
    let resized = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_identical(
        &export(&mut r, id, 1.0).expect("resized"),
        &fresh_image(&resized, &series, &values),
        "a resized fill",
    );
    lent(&values, |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .fit_layout(groups)
    })
    .expect("fit");
    let fitted = r.monotonic_chart_ref(id).expect("config").config().clone();
    assert_ne!(fitted, resized, "the fit moves the plot");
    assert_identical(
        &export(&mut r, id, 1.0).expect("fitted"),
        &fresh_image(&fitted, &series, &values),
        "a fitted fill",
    );
}

/// The pixels counted by [`misses`] at 1 px, as `(x, y, painted in a)`.
fn miss_set(a: &RasterImage, b: &RasterImage) -> Vec<(u32, u32, bool)> {
    let near = |img: &RasterImage, x: u32, y: u32| {
        (x.saturating_sub(1)..=(x + 1).min(img.width - 1)).any(|xx| {
            (y.saturating_sub(1)..=(y + 1).min(img.height - 1)).any(|yy| painted(img, xx, yy))
        })
    };
    let mut set = Vec::new();
    for y in 0..a.height {
        for x in 0..a.width {
            if painted(a, x, y) && !near(b, x, y) {
                set.push((x, y, true));
            }
            if painted(b, x, y) && !near(a, x, y) {
                set.push((x, y, false));
            }
        }
    }
    set
}

/// Dashboard-themed charts, light (`dashboard`) and dark
/// (`dashboard-dark`): each preset's palette and fill opacity reach the
/// monotonic fill as they reach a line's. The envelope fill stays within one
/// pixel of the full fill at 1x and 2x, apart from what the same themed
/// lines without a fill already differ by: the fill adds no pixel beyond
/// the tolerance.
#[test]
fn dashboard_themed_fills_match_the_full_fill() {
    use renderer::theme::{Theme, ThemeScope};
    // A slow swing with noise, about 370 samples per column: the themed
    // line leaves the fill in view.
    let values: Vec<f64> = (0..200_000usize)
        .map(|i| (i as f64 * 3e-5).sin() + 0.1 * ((i * 2654435761) % 1000) as f64 / 1000.0)
        .collect();
    let config = bare_config(600, 300, (0.0, 199_999.0), (-1.6, 1.6));
    for family in ["dashboard", "dashboard-dark"] {
        let theme = |config: &mut renderer::Config, series: &mut [SeriesConfig]| {
            Theme::apply_named(family, config, series, ThemeScope::All).expect("dashboard theme");
            // The theme fills the plot; the comparison reads painted pixels.
            config.background = None;
            config.plot_background = None;
        };
        let mut p = filled_pair(config.clone(), &values, 1.0, -0.4, theme);
        let monotonic = p.r.monotonic_chart_ref(p.monotonic).expect("series");
        let line = monotonic.series()[0]
            .monotonic()
            .expect("monotonic")
            .line
            .clone();
        let full = p.r.chart(p.full).expect("series").series()[0].clone();
        let renderer::data_config::DataRenderType::Xy(renderer::data_config::XySeries {
            line: Some(full_line),
            ..
        }) = &full.render_type
        else {
            panic!("the full draw is an x-y line");
        };
        assert_eq!(
            &line, full_line,
            "{family}: the theme styles both lines and fills alike"
        );
        assert!(
            line.fill_color.is_some(),
            "{family}: the theme sets the fill colour"
        );
        // The same themed lines without a fill.
        let mut plain = filled_pair(config.clone(), &values, 1.0, -0.4, |config, series| {
            theme(config, series);
            for item in series.iter_mut() {
                use renderer::data_config::{DataRenderType, XySeries};
                match &mut item.render_type {
                    DataRenderType::MonotonicLine(monotonic) => monotonic.line.fill = None,
                    DataRenderType::Xy(XySeries {
                        line: Some(line), ..
                    }) => line.fill = None,
                    _ => {}
                }
            }
        });
        for scale in [1.0, 2.0] {
            let (full, monotonic) = p.images(scale, &values, 0.0, 1.0);
            let (plain_full, plain_monotonic) = plain.images(scale, &values, 0.0, 1.0);
            let filled_only = (0..monotonic.height)
                .flat_map(|y| (0..monotonic.width).map(move |x| (x, y)))
                .filter(|&(x, y)| painted(&monotonic, x, y) && !painted(&plain_monotonic, x, y))
                .count();
            assert!(
                filled_only > 1_000,
                "{family}: the fill is drawn: {filled_only}"
            );
            let what = format!("{family} at {scale}x");
            let diff = fill_diff(&full, &monotonic);
            let line_misses = miss_set(&plain_full, &plain_monotonic);
            eprintln!(
                "M2 fill {what}: misses(1px)={} misses(0px)={} differing={} of {} mean|d|={:.3} max|d|={} (unfilled lines: {})",
                diff.misses_1px,
                diff.misses_0px,
                diff.differing,
                full.width * full.height,
                diff.mean,
                diff.max,
                line_misses.len()
            );
            let fill_misses = miss_set(&full, &monotonic);
            assert!(
                fill_misses.iter().all(|miss| line_misses.contains(miss)),
                "{what}: the fill adds pixels further apart than 1 px: {fill_misses:?} beyond {line_misses:?}"
            );
        }
    }
}

/// Picks on a filled monotonic series: the fill is drawn ink, so a pointer
/// inside it hits the series, as a filled line's fill does, and the pick
/// reports the logical index of a kept point; outside the fill nothing is
/// picked. The picked highlight and `step_selection` keep working.
#[test]
fn a_filled_series_picks_and_highlights_its_kept_points() {
    let values = signal_values(0..100_000);
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let p = filled_pair(config.clone(), &values, 1.0, -1.5, |_, _| {});
    let (mut r, id, full) = (p.r, p.monotonic, p.full);
    // Inside the fill, well below the line and above the baseline.
    let i = 50_000;
    let inside = pixel_of(&config, i as f64, -1.45);
    assert!(values[i] > -1.0, "the line is far above the point");
    let index = picked_index(&pick(&mut r, id, inside)).expect("the fill is picked");
    assert!(
        matches!(
            pick_full(&mut r, full, inside),
            Some(renderer::PickedData::Point { .. })
        ),
        "a filled line's fill picks the same way"
    );
    assert!(
        r.monotonic_chart_ref(id)
            .expect("kept")
            .kept_point("m", index)
            .expect("kept")
            .is_some(),
        "the pick reports a kept point"
    );
    // Above the line, outside the fill.
    let above = pixel_of(&config, i as f64, 1.58);
    assert_eq!(pick(&mut r, id, above), None, "outside the fill");
    assert_eq!(
        pick_full(&mut r, full, above),
        None,
        "outside the full fill"
    );
    // The highlight rings the picked kept point; a step moves it.
    let plain = export(&mut r, id, 1.0).expect("plain");
    select(&mut r, id, Some(index));
    let ringed = export(&mut r, id, 1.0).expect("ringed");
    assert!(differing(&plain, &ringed) > 0, "the highlight is drawn");
    let stepped = r
        .monotonic_chart(id)
        .expect("chart")
        .step_selection(1, 0)
        .expect("step");
    assert!(stepped, "the selection steps to the next kept point");
}

/// A filled monotonic document round-trips through JSON byte for byte,
/// and draws the same image, at 1x and 2x, once its source is lent.
#[cfg(feature = "serde")]
#[test]
fn a_filled_document_round_trip_draws_the_same_image() {
    let values = signal_values(0..20_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 19_999.0), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(config, vec![filled_monotonic("m", 1.0, 0.25)])
        .expect("chart");
    set(&mut r, id, &values, 0.0, 1.0);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let series = r.monotonic_chart_ref(id).expect("series").series().to_vec();
    let series_json = serde_json::to_string(&series).expect("series json");
    assert!(series_json.contains("\"ToBaseline\":0.25"), "{series_json}");
    let config_json = serde_json::to_string(&config).expect("config json");
    let config_back: renderer::Config = serde_json::from_str(&config_json).expect("config");
    let series_back: Vec<SeriesConfig> = serde_json::from_str(&series_json).expect("series");
    assert_eq!(series_back, series);
    assert_eq!(
        serde_json::to_string(&series_back).expect("json"),
        series_json
    );
    let mut back = renderer();
    let back_id = back
        .register_monotonic_chart(config_back, series_back)
        .expect("chart");
    set(&mut back, back_id, &values, 0.0, 1.0);
    for scale in [1.0, 2.0] {
        let lend = |r: &mut Renderer, id| {
            let channels = [values.as_slice()];
            let source = MonotonicSlices::new(0.0, 1.0, &channels);
            export_with(r, id, scale, &[MonotonicGroupRef::new("g", &source)])
        };
        assert_identical(
            &lend(&mut back, back_id),
            &lend(&mut r, id),
            &format!("round trip at {scale}x"),
        );
    }
}

/// A fill to another series is refused on a monotonic series, by the
/// monotonic chart and by `set_series`, and changes nothing.
#[test]
fn a_fill_to_another_series_is_refused() {
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 99.0), (-1.6, 1.6));
    // `fill_between` is an x-y helper; the fill is written directly.
    let mut series = named_monotonic("m", 1.0);
    if let renderer::data_config::DataRenderType::MonotonicLine(m) = &mut series.render_type {
        m.line.fill = Some(renderer::LineFill::ToSeries("other".into()));
    }
    let refused = r.register_monotonic_chart(config.clone(), vec![series.clone()]);
    assert!(
        matches!(
            &refused,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicFill,
                ..
            }) | Err(FiggyError::InvalidConfig {
                kind: renderer::RuleKind::MonotonicFill,
                ..
            })
        ),
        "{refused:?}"
    );
    let id = r
        .register_monotonic_chart(config, vec![filled_monotonic("m", 1.0, 0.0)])
        .expect("a fill to a baseline is accepted");
    let before = r.monotonic_chart_ref(id).expect("series").series().to_vec();
    let refused = r
        .monotonic_chart(id)
        .expect("chart")
        .set_series(vec![series]);
    assert!(refused.is_err(), "set_series refuses a fill to a series");
    assert_eq!(
        r.monotonic_chart_ref(id).expect("series").series(),
        before.as_slice()
    );
}

/// A filled series on an overlay with its own y axis, and on a subplot with
/// its own x range and width: each envelope fill paints within one pixel of
/// the full fill of the same layer, at 1x and 2x.
#[test]
fn filled_overlays_and_subplots_match_the_full_fill() {
    let values = signal_values(0..100_000);
    let mut r = renderer();
    upload_full(&mut r, &values, 0.0, 1.0);
    let overlaid = |mut config: renderer::Config, series: &str| {
        let mut overlay = renderer::OverlayLayer::default();
        overlay.y_axis.min = -3.0;
        overlay.y_axis.max = 2.0;
        overlay.series = vec![series.into()];
        config.overlays.push(overlay);
        config
    };
    let subplotted = |series: &str| {
        let mut parent = bare_config(600, 300, (0.0, 1.0), (0.0, 1.0));
        let mut sub = bare_config(400, 200, (10_000.0, 90_000.0), (-1.6, 1.6));
        sub.chart_area.0.y = 300;
        parent.subplots = vec![
            renderer::Subplot::new(sub, &[])
                .with_series(vec![series.into()])
                .with_text_scale(Default::default()),
        ];
        parent
    };
    let config = bare_config(600, 300, (0.0, 99_999.0), (-1.6, 1.6));
    let layouts: [(&str, Box<dyn Fn(&str) -> renderer::Config>); 2] = [
        (
            "overlay",
            Box::new(|series| overlaid(config.clone(), series)),
        ),
        ("subplot", Box::new(subplotted)),
    ];
    for (what, layout) in &layouts {
        let full = r
            .register_chart(layout("full"), vec![filled_full(1.0, -1.0)])
            .expect("full");
        let id = format!("m_{what}");
        let monotonic = r
            .register_monotonic_chart(layout(&id), vec![filled_monotonic(&id, 1.0, -1.0)])
            .expect("monotonic");
        let range = if *what == "subplot" {
            MonotonicRange::X {
                min: 10_000.0,
                max: 90_000.0,
            }
        } else {
            MonotonicRange::X {
                min: 0.0,
                max: 99_999.0,
            }
        };
        set_range(&mut r, monotonic, &values, 0.0, 1.0, range).expect("full call");
        for scale in [1.0, 2.0] {
            let full_image = r
                .export_rgba(
                    ExportSource::Registered(full),
                    ExportOptions::document(scale),
                )
                .block_on()
                .expect("full");
            let monotonic_image = lent(&values, |groups| {
                r.export_rgba(
                    ExportSource::Monotonic {
                        chart: monotonic,
                        monotonic: groups,
                    },
                    ExportOptions::document(scale),
                )
                .block_on()
            })
            .expect("monotonic");
            assert_fill_within_one_pixel(
                &full_image,
                &monotonic_image,
                &format!("{what} at {scale}x"),
            );
        }
        r.chart_mut(full).expect("full").remove().expect("remove");
        r.monotonic_chart(monotonic)
            .expect("monotonic")
            .remove()
            .expect("remove");
    }
}

// ---------------------------------------------------------------------------
// #569: what a long-lived view draws across slides
// ---------------------------------------------------------------------------

/// A view of monotonic chart `id` at its chart area.
fn chart_view(r: &mut Renderer, id: MonotonicChartId) -> renderer::ChartView {
    let config = r.monotonic_chart_ref(id).expect("chart").config().clone();
    r.create_chart_view(
        &renderer::Chart::new(config.clone()),
        config.chart_area.0,
        renderer::ViewOptions::new(),
    )
    .expect("view")
}

/// What the screen shows of monotonic chart `id` drawn through `view`.
fn shown(r: &mut Renderer, id: MonotonicChartId, view: &mut renderer::ChartView) -> RasterImage {
    let area = r
        .monotonic_chart_ref(id)
        .expect("chart")
        .config()
        .chart_area
        .0;
    let prepared = r
        .prepare_monotonic(&mut [renderer::MonotonicChartDrawItem { chart: id, view }])
        .expect("prepare");
    harness::capture_prepared(r, &prepared, (area.x + area.width, area.y + area.height))
}

/// What the screen shows of monotonic chart `id` through a view made now.
fn shown_fresh(r: &mut Renderer, id: MonotonicChartId) -> RasterImage {
    let mut view = chart_view(r, id);
    shown(r, id, &mut view)
}

/// A monotonic chart with every chrome layer drawn (grid, title, legend),
/// `per_column` samples per pixel column over its window, and the samples
/// that follow the window.
fn chromed(
    per_column: usize,
    extra_columns: usize,
) -> (Renderer, MonotonicChartId, Vec<f64>, usize) {
    let mut config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    config.legend.visible = true;
    config.grid.show_major_x = true;
    config.grid.show_major_y = true;
    config.chart_title.text = renderer::text::RichText::plain("slide", Color::BLACK, 14.0, "");
    config.chart_title.visible = true;
    let window = config.data_area().expect("area").0.width as usize * per_column;
    config.bottom_x.min = 0.0;
    config.bottom_x.max = window as f64;
    let values = signal_values(0..window + extra_columns * per_column);
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0).label("m")])
        .expect("chart");
    set(&mut r, id, &values[..window], 0.0, 1.0);
    (r, id, values, window)
}

/// The sliding append of `values` to group `g` of chart `id`.
fn slide(r: &mut Renderer, id: MonotonicChartId, values: &[f64]) {
    let piece = [values];
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &piece),
            MonotonicAppend::sliding(),
        )
        .expect("slide");
}

/// A slide re-rasters the grid and the decoration of a long-lived view but
/// writes no annotation texture when the chart has no annotations (#569),
/// and the view shows what a view made after the slide shows, byte for
/// byte. So do a full call at another range and a resize, and the exports
/// at 1x and 2x are those of the same document and samples on a fresh
/// renderer.
#[test]
fn a_long_lived_view_draws_slides_as_a_fresh_view() {
    let per_column = 10;
    let (mut r, id, values, window) = chromed(per_column, 30);
    let mut view = chart_view(&mut r, id);
    let first = shown(&mut r, id, &mut view);
    assert_identical(&first, &shown_fresh(&mut r, id), "the first frame");
    let mut stamps = view.layer_stamps();
    let mut at = window;
    for columns in [1, 3, 7] {
        let k = columns * per_column;
        slide(&mut r, id, &values[at..at + k]);
        at += k;
        let frame = shown(&mut r, id, &mut view);
        let now = view.layer_stamps();
        assert_eq!(
            now.annotations, stamps.annotations,
            "slid by {columns} columns: an empty annotation layer is not written"
        );
        assert_eq!(now.grid, stamps.grid + 1, "slid by {columns} columns");
        assert_eq!(
            now.decoration,
            stamps.decoration + 1,
            "slid by {columns} columns"
        );
        assert!(
            differing(&frame, &first) > 0,
            "slid by {columns} columns: the image moved"
        );
        assert_identical(
            &frame,
            &shown_fresh(&mut r, id),
            &format!("slid by {columns} columns"),
        );
        stamps = now;
    }

    // A full call at another range.
    let (from, to) = ((at - window / 2) as f64, at as f64);
    set_range(
        &mut r,
        id,
        &values[..at],
        0.0,
        1.0,
        MonotonicRange::X { min: from, max: to },
    )
    .expect("full call");
    let frame = shown(&mut r, id, &mut view);
    assert_eq!(
        view.layer_stamps().annotations,
        stamps.annotations,
        "full call"
    );
    assert_identical(&frame, &shown_fresh(&mut r, id), "a full call");

    // A resize of the chart area.
    let narrower = renderer::layout::Rect {
        x: 0,
        y: 0,
        width: 480,
        height: 260,
    };
    lent(&values[..at], |groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, groups)
    })
    .expect("resize");
    let frame = shown(&mut r, id, &mut view);
    assert_eq!(
        view.layer_stamps().annotations,
        stamps.annotations,
        "resize"
    );
    assert_eq!((frame.width, frame.height), (480, 260));
    assert_identical(&frame, &shown_fresh(&mut r, id), "a resize");

    // The exports at 1x and 2x: the same document and samples on a fresh
    // renderer, which never drew a view.
    let config = r.monotonic_chart_ref(id).expect("chart").config().clone();
    let range = x_range(&r, id);
    let mut fresh = renderer();
    let twin = fresh
        .register_monotonic_chart(config, vec![monotonic_series(1.0).label("m")])
        .expect("twin");
    set_range(&mut fresh, twin, &values[..at], 0.0, 1.0, range).expect("twin full call");
    for scale in [1.0, 2.0] {
        let (ours, theirs) = lent(&values[..at], |groups| {
            (
                export_with(&mut r, id, scale, groups),
                export_with(&mut fresh, twin, scale, groups),
            )
        });
        assert_identical(&ours, &theirs, &format!("export at {scale}x"));
    }
}

/// With an annotation anchored in the data, a slide moves it, so the
/// annotation layer is written on every slide; removing the annotation
/// writes it once more (its textures go), and the slides after that leave
/// it alone (#569). Each frame is a fresh view's, byte for byte.
#[test]
fn a_slide_writes_the_annotation_layer_only_while_it_draws() {
    let per_column = 10;
    let (mut r, id, values, window) = chromed(per_column, 30);
    let mut config = r.monotonic_chart_ref(id).expect("chart").config().clone();
    config
        .annotations
        .items
        .push(renderer::Annotation::new(renderer::AnnotationKind::Span {
            axis: renderer::AnnotationAxis::X,
            from: (window / 2) as f64,
            to: (window / 2 + window / 8) as f64,
            fill: Color::new(1.0, 0.0, 0.0, 0.4),
        }));
    edit(&mut r, id, config).expect("annotate");
    let mut view = chart_view(&mut r, id);
    shown(&mut r, id, &mut view);
    let mut stamps = view.layer_stamps();
    let mut at = window;
    for columns in [2, 5] {
        let k = columns * per_column;
        slide(&mut r, id, &values[at..at + k]);
        at += k;
        let frame = shown(&mut r, id, &mut view);
        let now = view.layer_stamps();
        assert_eq!(
            now.annotations,
            stamps.annotations + 1,
            "slid by {columns} columns: the span moved"
        );
        assert_identical(
            &frame,
            &shown_fresh(&mut r, id),
            &format!("annotated, slid by {columns} columns"),
        );
        stamps = now;
    }

    let mut config = r.monotonic_chart_ref(id).expect("chart").config().clone();
    config.annotations.items.clear();
    edit(&mut r, id, config).expect("remove the annotation");
    let frame = shown(&mut r, id, &mut view);
    assert_eq!(
        view.layer_stamps().annotations,
        stamps.annotations + 1,
        "dropping the textures writes the layer"
    );
    assert_identical(&frame, &shown_fresh(&mut r, id), "annotation removed");
    stamps = view.layer_stamps();

    slide(&mut r, id, &values[at..at + 4 * per_column]);
    let frame = shown(&mut r, id, &mut view);
    assert_eq!(
        view.layer_stamps().annotations,
        stamps.annotations,
        "an emptied layer is not written on a slide"
    );
    assert_identical(&frame, &shown_fresh(&mut r, id), "emptied, then slid");
}

/// A zoom of a monotonic chart re-plans its ticks, as a view move of a
/// general chart does (`tick::axis_major_spacing` of the shown range): the
/// x range `set_monotonic` writes and the y range `MonotonicConfig` sets
/// both take the spacing planned for them. A slide at the same span keeps
/// the spacing. Before, both kept the spacing of the last autoscale, so a
/// zoom left too few ticks or none.
#[test]
fn a_zoom_re_plans_the_ticks_and_a_slide_keeps_them() {
    let n = 100_000;
    let values = signal_values(0..n);
    let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-150.0, 300.0));
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.0)])
        .expect("chart");
    set_range(&mut r, id, &values, 0.0, 1.0, MonotonicRange::Autoscale).expect("autoscale");
    let spacing = |r: &Renderer| {
        let config = r.monotonic_chart_ref(id).expect("chart").config();
        (config.bottom_x.major_spacing, config.left_y.major_spacing)
    };
    let planned = |min: f64, max: f64| {
        renderer::tick::axis_major_spacing(&renderer::config::AxisScale::Linear, min, max)
    };
    let (wide, _) = spacing(&r);
    // Zoomed in on x: the spacing of the new span.
    set_range(
        &mut r,
        id,
        &values,
        0.0,
        1.0,
        MonotonicRange::X {
            min: 40_000.0,
            max: 40_700.0,
        },
    )
    .expect("zoom");
    let (zoomed, _) = spacing(&r);
    assert_eq!(zoomed, planned(40_000.0, 40_700.0));
    assert!(
        zoomed < wide / 10.0,
        "the zoom re-planned x: {wide} -> {zoomed}"
    );
    // A slide at the same span keeps it.
    set_range(
        &mut r,
        id,
        &values,
        0.0,
        1.0,
        MonotonicRange::X {
            min: 40_250.0,
            max: 40_950.0,
        },
    )
    .expect("slide");
    assert_eq!(spacing(&r).0, zoomed, "a slide keeps the x ticks");
    // A zoom of y through the editor.
    r.monotonic_chart(id)
        .expect("chart")
        .edit_config(|editor| {
            editor
                .axis(renderer::layout::Side::Left)
                .set_range(-1.5, 2.5)
        })
        .expect("edit")
        .expect("y range");
    assert_eq!(spacing(&r).1, planned(-1.5, 2.5), "the y zoom re-planned y");
}

// ---------------------------------------------------------------------------
// #618: several groups on one x axis
// ---------------------------------------------------------------------------

/// Two groups on one x axis at other intervals and starts: `a` at 1 kHz
/// from 0, `b` at 10 Hz from 0.05 s.
struct TwoRates {
    a: Vec<f64>,
    b: Vec<f64>,
}

const A_INTERVAL: f64 = 1e-3;
const B_INTERVAL: f64 = 0.1;
const B_START: f64 = 0.05;

impl TwoRates {
    fn new(seconds: usize) -> Self {
        Self {
            a: signal_values(0..seconds * 1000),
            b: (0..seconds * 10).map(|i| 0.8 * signal(i * 977)).collect(),
        }
    }

    /// Both sources, lent to `call`.
    fn lent<T>(&self, call: impl FnOnce(&[MonotonicGroupRef<'_>]) -> T) -> T {
        let (a, b) = ([self.a.as_slice()], [self.b.as_slice()]);
        let a = MonotonicSlices::new(0.0, A_INTERVAL, &a);
        let b = MonotonicSlices::new(B_START, B_INTERVAL, &b);
        call(&[
            MonotonicGroupRef::new("ga", &a),
            MonotonicGroupRef::new("gb", &b),
        ])
    }

    /// Group `a`'s source alone.
    fn lent_a<T>(&self, call: impl FnOnce(&[MonotonicGroupRef<'_>]) -> T) -> T {
        let a = [self.a.as_slice()];
        let a = MonotonicSlices::new(0.0, A_INTERVAL, &a);
        call(&[MonotonicGroupRef::new("ga", &a)])
    }
}

fn two_rate_series() -> Vec<SeriesConfig> {
    vec![
        SeriesConfig::monotonic_line("a", "ga", 0).color(BLUE),
        SeriesConfig::monotonic_line("b", "gb", 0).color(Color::BLACK),
    ]
}

/// A monotonic chart of both groups, set by one call at `range`.
fn two_rate_chart(data: &TwoRates, x: (f64, f64)) -> (Renderer, MonotonicChartId) {
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(bare_config(800, 400, x, (-2.0, 2.0)), two_rate_series())
        .expect("chart");
    let updates = data
        .lent(|groups| {
            r.monotonic_chart(id)
                .expect("monotonic chart")
                .set_monotonic_groups(groups, MonotonicRange::X { min: x.0, max: x.1 })
        })
        .expect("set_monotonic_groups");
    assert_eq!(updates.len(), 2);
    assert_eq!(
        (updates[0].len, updates[1].len),
        (data.a.len(), data.b.len())
    );
    (r, id)
}

/// The same samples as two lines through host columns, on `config`.
fn two_rate_full(r: &mut Renderer, data: &TwoRates, config: renderer::Config) -> ChartId {
    let xa: Vec<f64> = (0..data.a.len()).map(|i| i as f64 * A_INTERVAL).collect();
    let xb: Vec<f64> = (0..data.b.len())
        .map(|i| B_START + i as f64 * B_INTERVAL)
        .collect();
    r.upsert_column("xa", &xa).expect("xa");
    r.upsert_column("ya", &data.a).expect("ya");
    r.upsert_column("xb", &xb).expect("xb");
    r.upsert_column("yb", &data.b).expect("yb");
    r.register_chart(
        config,
        vec![
            SeriesConfig::line("fa", "xa", "ya").color(BLUE),
            SeriesConfig::line("fb", "xb", "yb").color(Color::BLACK),
        ],
    )
    .expect("full chart")
}

fn x_of(r: &Renderer, id: MonotonicChartId) -> (f64, f64) {
    let axis = &r.monotonic_chart_ref(id).expect("config").config().bottom_x;
    (axis.min, axis.max)
}

fn groups_needing(r: &Renderer, id: MonotonicChartId) -> usize {
    r.monotonic_chart_ref(id)
        .expect("needs_source")
        .needs_source()
        .expect("needs_source")
        .len()
}

/// One call reduces both groups at the shared mapping: the draw matches the
/// full draw of both lines within one pixel at 1x and 2x (M2), and the
/// single-group call, which cannot lend the other group, is still refused.
#[test]
fn several_groups_on_one_x_axis_set_their_range_together() {
    let data = TwoRates::new(10);
    let (mut r, id) = two_rate_chart(&data, (0.0, 10.0));
    assert_eq!(groups_needing(&r, id), 0);

    // One group alone cannot move the shared axis.
    let before = export(&mut r, id, 1.0).expect("before");
    let config_before = r.monotonic_chart_ref(id).expect("config").config().clone();
    let refused = data.lent_a(|groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic_groups(groups, MonotonicRange::X { min: 2.0, max: 8.0 })
    });
    assert!(
        matches!(refused, Err(FiggyError::MonotonicSourceRequired { ref series_id, .. }) if series_id == "b"),
        "{refused:?}"
    );
    let channels = [data.a.as_slice()];
    let single = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic(
            "ga",
            &MonotonicSlices::new(0.0, A_INTERVAL, &channels),
            MonotonicRange::X { min: 2.0, max: 8.0 },
        );
    assert!(
        matches!(single, Err(FiggyError::MonotonicSourceRequired { .. })),
        "{single:?}"
    );
    assert_eq!(
        r.monotonic_chart_ref(id).expect("config").config(),
        &config_before,
        "refused calls change nothing"
    );
    assert_identical(&export(&mut r, id, 1.0).expect("after"), &before, "refused");

    // Both together move it.
    data.lent(|groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic_groups(groups, MonotonicRange::X { min: 2.0, max: 8.0 })
    })
    .expect("both groups");
    assert_eq!(x_of(&r, id), (2.0, 8.0));
    assert_eq!(groups_needing(&r, id), 0);
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    let full = two_rate_full(&mut r, &data, config);
    for scale in [1.0, 2.0] {
        let full_image = export(&mut r, full, scale).expect("full");
        let image = if scale == 1.0 {
            export(&mut r, id, scale).expect("monotonic")
        } else {
            data.lent(|groups| export_with(&mut r, id, scale, groups))
        };
        assert_within_one_pixel(&image, &full_image, &format!("both groups at {scale}x"));
    }

    // A resize takes both; so does a 2x export (above).
    let narrower = Rect {
        width: 600,
        ..r.monotonic_chart_ref(id)
            .expect("config")
            .config()
            .chart_area
            .0
    };
    data.lent(|groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .resize(narrower, None, None, groups)
    })
    .expect("resize with both");
    assert_eq!(groups_needing(&r, id), 0);
}

/// Autoscale fits x to the union of the groups' spans and y to every
/// series on the axis.
#[test]
fn several_groups_autoscale_to_the_union_of_their_spans() {
    let data = TwoRates::new(4);
    let (mut r, id) = two_rate_chart(&data, (0.0, 1.0));
    data.lent(|groups| {
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic_groups(groups, MonotonicRange::Autoscale)
    })
    .expect("autoscale");
    let (min, max) = x_of(&r, id);
    let a_end = (data.a.len() - 1) as f64 * A_INTERVAL;
    let b_end = B_START + (data.b.len() - 1) as f64 * B_INTERVAL;
    assert!(min <= 0.0 && max >= a_end.max(b_end), "{min}..{max}");
    // The same fit as one group whose span is the union.
    let mut one = renderer();
    let union = one
        .register_monotonic_chart(
            bare_config(800, 400, (0.0, 1.0), (-2.0, 2.0)),
            vec![SeriesConfig::monotonic_line("u", "gu", 0)],
        )
        .expect("chart");
    let span = [0.0, a_end.max(b_end)];
    let channels = [span.as_slice()];
    one.monotonic_chart(union)
        .expect("monotonic chart")
        .set_monotonic(
            "gu",
            &MonotonicSlices::new(0.0, a_end.max(b_end), &channels),
            MonotonicRange::Autoscale,
        )
        .expect("union");
    assert_eq!(x_of(&r, id), x_of(&one, union), "x fits the union");
    let y = &r.monotonic_chart_ref(id).expect("config").config().left_y;
    let lowest = data
        .a
        .iter()
        .chain(&data.b)
        .cloned()
        .fold(f64::MAX, f64::min);
    let highest = data
        .a
        .iter()
        .chain(&data.b)
        .cloned()
        .fold(f64::MIN, f64::max);
    assert!(
        y.min <= lowest && y.max >= highest,
        "y fits both groups: {}..{} for {lowest}..{highest}",
        y.min,
        y.max
    );
}

/// The calls refuse a group named twice and a group no series names, and
/// change nothing.
#[test]
fn several_group_calls_refuse_a_repeated_or_unknown_group() {
    let data = TwoRates::new(2);
    let (mut r, id) = two_rate_chart(&data, (0.0, 2.0));
    let before = r.monotonic_chart_ref(id).expect("config").config().clone();
    let a = [data.a.as_slice()];
    let a = MonotonicSlices::new(0.0, A_INTERVAL, &a);
    let twice = [
        MonotonicGroupRef::new("ga", &a),
        MonotonicGroupRef::new("ga", &a),
    ];
    let repeated = |result: &Result<Vec<MonotonicUpdate>, FiggyError>| {
        matches!(
            result,
            Err(FiggyError::InvalidConfig {
                kind: renderer::RuleKind::MonotonicGroupRepeated,
                ..
            })
        )
    };
    let set = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic_groups(&twice, MonotonicRange::Autoscale);
    assert!(repeated(&set), "{set:?}");
    let append = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic_groups(&twice, MonotonicAppend::sliding());
    assert!(repeated(&append), "{append:?}");
    let unknown = [MonotonicGroupRef::new("nope", &a)];
    let set = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic_groups(&unknown, MonotonicRange::Autoscale);
    assert!(
        matches!(set, Err(FiggyError::UnknownMonotonicGroup { ref group }) if group == "nope"),
        "{set:?}"
    );
    assert_eq!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .set_monotonic_groups(&[], MonotonicRange::Autoscale)
            .expect("no group"),
        Vec::new()
    );
    assert_eq!(r.monotonic_chart_ref(id).expect("config").config(), &before);
    assert_eq!(groups_needing(&r, id), 0);
}

/// A sliding append of both groups for the same second moves the shared
/// axis by that second, and draws as a full call on the slid window does,
/// within one pixel (M2). One group alone cannot slide the shared axis. A
/// growing append keeps the range.
#[test]
fn several_groups_slide_together() {
    let data = TwoRates::new(6);
    // The window shows the first 5 s.
    let first = TwoRates {
        a: data.a[..5000].to_vec(),
        b: data.b[..50].to_vec(),
    };
    let (mut r, id) = two_rate_chart(&first, (0.0, 5.0));
    let new_a = [&data.a[5000..]];
    let new_b = [&data.b[50..]];
    let new_a = MonotonicSlices::new(0.0, A_INTERVAL, &new_a);
    let new_b = MonotonicSlices::new(0.0, B_INTERVAL, &new_b);

    // One group alone is refused and changes nothing.
    let before = export(&mut r, id, 1.0).expect("before");
    let alone = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic_groups(
            &[MonotonicGroupRef::new("ga", &new_a)],
            MonotonicAppend::sliding(),
        );
    assert!(
        matches!(alone, Err(FiggyError::MonotonicSourceRequired { ref series_id, .. }) if series_id == "b"),
        "{alone:?}"
    );
    let single = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic("ga", &new_a, MonotonicAppend::sliding());
    assert!(single.is_err(), "{single:?}");
    assert_eq!(x_of(&r, id), (0.0, 5.0));
    assert_identical(
        &export(&mut r, id, 1.0).expect("after"),
        &before,
        "refused slide",
    );

    let updates = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic_groups(
            &[
                MonotonicGroupRef::new("ga", &new_a),
                MonotonicGroupRef::new("gb", &new_b),
            ],
            MonotonicAppend::sliding(),
        )
        .expect("both slide");
    assert_eq!((updates[0].len, updates[1].len), (6000, 60));
    let (min, max) = x_of(&r, id);
    assert!(
        (min - 1.0).abs() < 1e-9 && (max - 6.0).abs() < 1e-9,
        "the window moved by 1 s: {min}..{max}"
    );
    assert_eq!(groups_needing(&r, id), 0);
    // The same window by a full call on the whole data.
    let (mut fresh, fresh_id) = two_rate_chart(&data, (min, max));
    assert_within_one_pixel(
        &export(&mut r, id, 1.0).expect("slid"),
        &export(&mut fresh, fresh_id, 1.0).expect("full"),
        "slid window",
    );

    // A growing append keeps the range.
    let more_a = [&data.a[5990..]];
    let more_a = MonotonicSlices::new(0.0, A_INTERVAL, &more_a);
    let empty: [&[f64]; 1] = [&[]];
    let none_b = MonotonicSlices::new(0.0, B_INTERVAL, &empty);
    r.monotonic_chart(id)
        .expect("monotonic chart")
        .append_monotonic_groups(
            &[
                MonotonicGroupRef::new("ga", &more_a),
                MonotonicGroupRef::new("gb", &none_b),
            ],
            MonotonicAppend::growing(),
        )
        .expect("growing");
    assert_eq!(x_of(&r, id), (min, max));
}

/// Picks and `step_selection` report logical sample indices in both groups
/// after a call of both, without the sources (M6).
#[test]
fn several_groups_pick_and_step_their_kept_points() {
    let data = TwoRates::new(10);
    let (mut r, id) = two_rate_chart(&data, (0.0, 10.0));
    let config = r.monotonic_chart_ref(id).expect("config").config().clone();
    // Group b is sparse (100 samples over 800 px): every sample is kept.
    for i in [12usize, 55, 81] {
        let at = pixel_of(&config, B_START + i as f64 * B_INTERVAL, data.b[i]);
        match pick(&mut r, id, at) {
            Some(renderer::PickedData::Point {
                point_index,
                series_id,
                ..
            }) => assert_eq!((series_id.as_str(), point_index), ("b", i)),
            other => panic!("sample {i} of b: {other:?}"),
        }
    }
    // A kept point of a, stepped along its kept points.
    let kept: Vec<usize> = (0..data.a.len())
        .filter(|&i| {
            r.monotonic_chart_ref(id)
                .expect("kept")
                .kept_point("a", i)
                .expect("kept")
                .is_some()
        })
        .collect();
    assert!(kept.len() > 100);
    let mut config = r.monotonic_chart_ref(id).expect("config").config().clone();
    config.picked_data = Some(
        renderer::DataSelectionsConfig::empty()
            .with_visible(true)
            .with_refs(vec![renderer::PickedDataRef::Point {
                series_id: "a".into(),
                source_id: None,
                point_index: kept[10],
            }]),
    );
    edit(&mut r, id, config).expect("select");
    assert!(
        r.monotonic_chart(id)
            .expect("monotonic chart")
            .step_selection(1, 0)
            .expect("step")
    );
    let selected = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .picked_data
        .as_ref()
        .and_then(|s| s.refs.first())
        .cloned();
    assert!(
        matches!(
            selected,
            Some(renderer::PickedDataRef::Point { ref series_id, point_index, .. })
                if series_id == "a" && point_index == kept[11]
        ),
        "{selected:?}"
    );
}

/// No count limit (M7): more groups on one axis than any size the code
/// once capped (egui_figure's one live group, #618) all move together.
#[test]
fn many_groups_on_one_axis_move_together() {
    const GROUPS: usize = 40;
    let mut r = renderer();
    let names: Vec<String> = (0..GROUPS).map(|g| format!("g{g}")).collect();
    let series: Vec<SeriesConfig> = names
        .iter()
        .enumerate()
        .map(|(g, name)| SeriesConfig::monotonic_line(format!("s{g}"), name.as_str(), 0))
        .collect();
    let id = r
        .register_monotonic_chart(bare_config(600, 300, (0.0, 1.0), (-2.0, 2.0)), series)
        .expect("chart");
    let values: Vec<Vec<f64>> = (0..GROUPS)
        .map(|g| (0..200 + g * 7).map(|i| signal(i * (g + 1))).collect())
        .collect();
    let channels: Vec<[&[f64]; 1]> = values.iter().map(|v| [v.as_slice()]).collect();
    let sources: Vec<MonotonicSlices<'_, f64>> = channels
        .iter()
        .enumerate()
        .map(|(g, c)| MonotonicSlices::new(g as f64 * 1e-3, 1.0 / (100.0 + g as f64), c))
        .collect();
    let refs: Vec<MonotonicGroupRef<'_>> = names
        .iter()
        .zip(&sources)
        .map(|(name, source)| MonotonicGroupRef::new(name.as_str(), source))
        .collect();
    let updates = r
        .monotonic_chart(id)
        .expect("monotonic chart")
        .set_monotonic_groups(&refs, MonotonicRange::Autoscale)
        .expect("every group");
    assert_eq!(updates.len(), GROUPS);
    assert_eq!(groups_needing(&r, id), 0);
    let image = export(&mut r, id, 1.0).expect("draws");
    assert!(image.rgba.chunks_exact(4).any(|p| p[3] > 0));
}

/// A sample outside f32's range refuses the full call (#609), and the
/// refusal leaves no envelope column behind: the next full call with
/// samples the pool holds draws the line.
#[test]
fn a_sample_outside_f32_refuses_the_full_call_and_leaves_no_column() {
    let mut r = renderer();
    let config = bare_config(320, 200, (0.0, 99.0), (-2.0, 2.0));
    let id = r
        .register_monotonic_chart(config, vec![monotonic_series(1.5)])
        .expect("monotonic chart");
    let mut values = signal_values(0..100);
    values[40] = 1e300;
    for _ in 0..2 {
        let error = set_range(
            &mut r,
            id,
            &values,
            0.0,
            1.0,
            MonotonicRange::X {
                min: 0.0,
                max: 99.0,
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("outside the f32 range"),
            "{error}"
        );
    }
    let values = signal_values(0..100);
    set(&mut r, id, &values, 0.0, 1.0);
    let image = export(&mut r, id, 1.0).expect("export");
    let blue = image
        .rgba
        .chunks_exact(4)
        .filter(|p| p[2] > 200 && p[0] < 80 && p[1] < 80)
        .count();
    assert!(blue > 50, "the line is drawn: {blue} blue pixels");
}

// ---------------------------------------------------------------------------
// Following the newest samples (#587)
// ---------------------------------------------------------------------------

/// The follow every series of group `group` carries.
fn follows(r: &Renderer, id: MonotonicChartId, group: &str) -> Vec<Option<f64>> {
    r.monotonic_chart_ref(id)
        .expect("series")
        .series()
        .iter()
        .filter_map(|cfg| cfg.monotonic())
        .filter(|m| m.group == group)
        .map(|m| m.follow.map(|follow| follow.span))
        .collect()
}

fn shown_x(r: &Renderer, id: MonotonicChartId) -> (f64, f64) {
    let config = r.monotonic_chart_ref(id).expect("config").config();
    (config.bottom_x.min, config.bottom_x.max)
}

/// #587: a trailing full call shows the last `span` units; 100 appends of
/// uneven sizes, half of them asking for a growing append, keep the window
/// at the newest samples with the same span, and the image after them is
/// the image of a fresh chart's trailing full call on the same samples, at
/// 1x and 2x. A span longer than the samples shows them all, at the right.
#[test]
fn a_trailing_range_follows_the_newest_samples() {
    let values = signal_values(0..400_000);
    let span = 50_000.0;
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let id = r
        .register_monotonic_chart(config.clone(), vec![named_monotonic("m", 1.0)])
        .expect("chart");
    let mut at = 120_000;
    let channels = [&values[..at]];
    let update = r
        .monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &channels),
            MonotonicRange::Trailing { span },
        )
        .expect("trailing");
    let newest = (at - 1) as f64;
    assert_eq!(update.x_range, (newest - span, newest));
    assert_eq!(shown_x(&r, id), (newest - span, newest));
    assert_eq!(follows(&r, id, "g"), vec![Some(span)]);
    let mut size = 1usize;
    for step in 0..100 {
        size = (size * 7 + 13) % 3_001 + 1;
        let piece = [&values[at..at + size]];
        // Every other append asks to grow: a following group slides.
        let sliding = step % 2 == 0;
        r.monotonic_chart(id)
            .expect("chart")
            .append_monotonic(
                "g",
                &MonotonicSlices::new(0.0, 1.0, &piece),
                MonotonicAppend::new(sliding),
            )
            .unwrap_or_else(|error| panic!("append {step}: {error}"));
        at += size;
        let newest = (at - 1) as f64;
        let (min, max) = shown_x(&r, id);
        assert!(
            (max - newest).abs() < 1e-6 && ((max - min) - span).abs() < 1e-6,
            "append {step}: the window [{min}, {max}] trails {newest} by {span}"
        );
    }
    let fresh = r
        .register_monotonic_chart(config.clone(), vec![named_monotonic("fresh", 1.0)])
        .expect("fresh");
    let all = [&values[..at]];
    r.monotonic_chart(fresh)
        .expect("fresh")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &all),
            MonotonicRange::Trailing { span },
        )
        .expect("fresh trailing");
    assert_eq!(shown_x(&r, fresh), shown_x(&r, id));
    // The followed envelope, built by the slides, against the fresh full
    // call at 1x; at 2x both are reduced again from the samples.
    let followed = export(&mut r, id, 1.0).expect("followed");
    let full_call = export(&mut r, fresh, 1.0).expect("full call");
    assert_within_one_pixel(&followed, &full_call, "1x after the follow");
    assert_within_one_pixel(&full_call, &followed, "1x after the follow");
    let all_source = MonotonicSlices::new(0.0, 1.0, &all);
    let groups = [MonotonicGroupRef::new("g", &all_source)];
    assert_identical(
        &export_with(&mut r, id, 2.0, &groups),
        &export_with(&mut r, fresh, 2.0, &groups),
        "2x after the follow",
    );
    // A span longer than the samples: all of them, at the right.
    let short = [&values[..1_000]];
    r.monotonic_chart(fresh)
        .expect("fresh")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &short),
            MonotonicRange::Trailing { span },
        )
        .expect("long span");
    assert_eq!(shown_x(&r, fresh), (999.0 - span, 999.0));
}

/// #587: a full call with a fixed range pauses the follow (a growing
/// append then grows), and a trailing call resumes at the newest samples.
/// A span that is not finite and positive is refused and changes nothing.
#[test]
fn a_fixed_range_pauses_the_follow_and_trailing_resumes_it() {
    let values = signal_values(0..60_000);
    let mut r = renderer();
    let id = r
        .register_monotonic_chart(
            bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6)),
            vec![named_monotonic("m", 1.0)],
        )
        .expect("chart");
    let first = [&values[..20_000]];
    let source = MonotonicSlices::new(0.0, 1.0, &first);
    let mut chart = r.monotonic_chart(id).expect("chart");
    chart
        .set_monotonic("g", &source, MonotonicRange::Trailing { span: 5_000.0 })
        .expect("trailing");
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let refused = chart.set_monotonic("g", &source, MonotonicRange::Trailing { span: bad });
        assert!(
            matches!(
                refused,
                Err(FiggyError::InvalidConfig {
                    kind: renderer::RuleKind::MonotonicFollowSpan,
                    ..
                })
            ),
            "span {bad}: {refused:?}"
        );
    }
    assert_eq!(follows(&r, id, "g"), vec![Some(5_000.0)]);
    assert_eq!(shown_x(&r, id), (14_999.0, 19_999.0));
    // Paused at a fixed range: a growing append keeps the range.
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "g",
            &source,
            MonotonicRange::X {
                min: 0.0,
                max: 19_999.0,
            },
        )
        .expect("pause");
    assert_eq!(follows(&r, id, "g"), vec![None]);
    let more = [&values[20_000..21_000]];
    r.monotonic_chart(id)
        .expect("chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &more),
            MonotonicAppend::growing(),
        )
        .expect("growing append");
    assert_eq!(shown_x(&r, id), (0.0, 19_999.0));
    // Resumed at the newest samples.
    let all = [&values[..21_000]];
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &all),
            MonotonicRange::Trailing { span: 2_000.0 },
        )
        .expect("resume");
    assert_eq!(shown_x(&r, id), (18_999.0, 20_999.0));
    assert_eq!(follows(&r, id, "g"), vec![Some(2_000.0)]);
    // A resize keeps the follow: the next growing append still slides.
    let area = r
        .monotonic_chart_ref(id)
        .expect("config")
        .config()
        .chart_area
        .0;
    let source = MonotonicSlices::new(0.0, 1.0, &all);
    r.monotonic_chart(id)
        .expect("chart")
        .resize(
            Rect { width: 500, ..area },
            None,
            None,
            &[MonotonicGroupRef::new("g", &source)],
        )
        .expect("resize");
    assert_eq!(follows(&r, id, "g"), vec![Some(2_000.0)]);
    assert_eq!(shown_x(&r, id), (18_999.0, 20_999.0));
    let more = [&values[21_000..21_500]];
    r.monotonic_chart(id)
        .expect("chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &more),
            MonotonicAppend::growing(),
        )
        .expect("growing append after resize");
    assert_eq!(shown_x(&r, id), (19_499.0, 21_499.0));
}

/// #587 with several groups (#618): a trailing call of two groups follows
/// the later of their newest samples, both groups follow, and a growing
/// append of both slides them together by the larger span.
#[test]
fn several_groups_follow_together() {
    let values = signal_values(0..40_000);
    let (mut r, id) = two_groups(&values[..10_000]);
    let a = [&values[..10_000]];
    let b = [&values[..8_000]];
    let (sa, sb) = (
        MonotonicSlices::new(0.0, 1.0, &a),
        MonotonicSlices::new(0.0, 1.0, &b),
    );
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic_groups(
            &[
                MonotonicGroupRef::new("ga", &sa),
                MonotonicGroupRef::new("gb", &sb),
            ],
            MonotonicRange::Trailing { span: 3_000.0 },
        )
        .expect("trailing groups");
    assert_eq!(shown_x(&r, id), (6_999.0, 9_999.0));
    assert_eq!(follows(&r, id, "ga"), vec![Some(3_000.0)]);
    assert_eq!(follows(&r, id, "gb"), vec![Some(3_000.0)]);
    let na = [&values[10_000..10_500]];
    let nb = [&values[8_000..8_200]];
    let (na, nb) = (
        MonotonicSlices::new(0.0, 1.0, &na),
        MonotonicSlices::new(0.0, 1.0, &nb),
    );
    r.monotonic_chart(id)
        .expect("chart")
        .append_monotonic_groups(
            &[
                MonotonicGroupRef::new("ga", &na),
                MonotonicGroupRef::new("gb", &nb),
            ],
            MonotonicAppend::growing(),
        )
        .expect("append groups");
    assert_eq!(shown_x(&r, id), (7_499.0, 10_499.0));
    // A lagging group that appends more without passing the newest sample
    // does not push the window past it: the window ends at the newest
    // sample of the groups (gb reaches 10,199, ga 10,599).
    let na = [&values[10_500..10_600]];
    let nb = [&values[8_200..10_200]];
    let (na, nb) = (
        MonotonicSlices::new(0.0, 1.0, &na),
        MonotonicSlices::new(0.0, 1.0, &nb),
    );
    r.monotonic_chart(id)
        .expect("chart")
        .append_monotonic_groups(
            &[
                MonotonicGroupRef::new("ga", &na),
                MonotonicGroupRef::new("gb", &nb),
            ],
            MonotonicAppend::growing(),
        )
        .expect("append the lagging group");
    assert_eq!(shown_x(&r, id), (7_599.0, 10_599.0));
    // An autoscale of one group stops that group's follow only.
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "gb",
            &sb,
            MonotonicRange::X {
                min: 7_599.0,
                max: 10_599.0,
            },
        )
        .expect("pause gb");
    assert_eq!(follows(&r, id, "ga"), vec![Some(3_000.0)]);
    assert_eq!(follows(&r, id, "gb"), vec![None]);
}

/// #587: the follow is part of the document. A series that does not follow
/// writes no `follow` key, so older documents re-serialize unchanged; one
/// that follows round-trips; a group whose series follow differently, or a
/// span that is not finite and positive, is refused.
#[test]
fn the_follow_round_trips_and_a_group_follows_alike() {
    let plain = SeriesConfig::monotonic_line("m", "g", 0);
    let json = serde_json::to_string(&plain).expect("json");
    assert!(!json.contains("follow"), "{json}");
    let mut following = plain.clone();
    if let renderer::DataRenderType::MonotonicLine(m) = &mut following.render_type {
        m.follow = Some(renderer::MonotonicFollow::new(12.5));
    }
    let json = serde_json::to_string(&following).expect("json");
    assert!(json.contains("\"follow\":{\"span\":12.5}"), "{json}");
    let back: SeriesConfig = serde_json::from_str(&json).expect("parse");
    assert_eq!(back, following);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let other = SeriesConfig::monotonic_line("n", "g", 0);
    let mixed = r.register_monotonic_chart(config.clone(), vec![following.clone(), other]);
    assert!(
        matches!(
            mixed,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicFollowMixed,
                ..
            })
        ),
        "{mixed:?}"
    );
    let mut bad = following;
    if let renderer::DataRenderType::MonotonicLine(m) = &mut bad.render_type {
        m.follow = Some(renderer::MonotonicFollow::new(0.0));
    }
    let refused = r.register_monotonic_chart(config, vec![bad]);
    assert!(
        matches!(
            refused,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicFollowSpan,
                ..
            })
        ),
        "{refused:?}"
    );
}

// ---------------------------------------------------------------------------
// Fitting y to the view (MonotonicLineSeries::fit_y)
// ---------------------------------------------------------------------------

/// `series` with its fit to the view set to `on`.
fn fitting(mut series: SeriesConfig, on: bool) -> SeriesConfig {
    if let renderer::DataRenderType::MonotonicLine(m) = &mut series.render_type {
        m.fit_y = on;
    }
    series
}

/// The y range the fit gives samples `values[first..=last]`: their lowest
/// and highest value, padded by 5 % on each side, as `Autoscale` pads.
fn padded(values: &[f64], first: usize, last: usize) -> (f64, f64) {
    let (lo, hi) = values[first..=last]
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let pad = (hi - lo) * 0.05;
    (lo - pad, hi + pad)
}

fn shown_y(r: &Renderer, id: MonotonicChartId) -> (f64, f64) {
    let config = r.monotonic_chart_ref(id).expect("config").config();
    (config.left_y.min, config.left_y.max)
}

fn assert_close(got: (f64, f64), want: (f64, f64), what: &str) {
    assert!(
        (got.0 - want.0).abs() < 1e-12 && (got.1 - want.1).abs() < 1e-12,
        "{what}: y range {got:?}, the samples in view give {want:?}"
    );
}

/// With `fit_y` on, every call that moves the x mapping fits y to the
/// exact extremes of the samples in view: a zoom, a pan, a sliding append
/// and a resize. The envelope keeps each column's true lowest and highest
/// sample, so the range is the samples' own, not an estimate. A chart
/// without the fit keeps the y range the host set.
#[test]
fn fit_y_fits_the_samples_in_view_on_zoom_pan_append_and_resize() {
    let values = signal_values(0..400_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-9.0, 9.0));
    let id = r
        .register_monotonic_chart(config.clone(), vec![fitting(monotonic_series(1.0), true)])
        .expect("chart");
    let plain = r
        .register_monotonic_chart(config, vec![named_monotonic("p", 1.0)])
        .expect("plain chart");
    let channels = [values.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    for (min, max) in [
        (10_000.0, 30_000.0),
        (25_000.0, 26_000.0),
        (180_000.0, 380_000.0),
    ] {
        for chart in [id, plain] {
            r.monotonic_chart(chart)
                .expect("chart")
                .set_monotonic("g", &source, MonotonicRange::X { min, max })
                .expect("zoom");
        }
        assert_close(
            shown_y(&r, id),
            padded(&values, min as usize, max as usize),
            &format!("x {min}..{max}"),
        );
        assert_eq!(shown_y(&r, plain), (-9.0, 9.0), "the plain chart keeps y");
    }

    // A sliding append moves the window by the new samples and fits again.
    let at = 380_001;
    let start = 200_000;
    let window = [&values[start..at]];
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "g",
            &MonotonicSlices::new(start as f64, 1.0, &window),
            MonotonicRange::X {
                min: 200_000.0,
                max: 380_000.0,
            },
        )
        .expect("window");
    let fresh = [&values[at..at + 15_000]];
    r.monotonic_chart(id)
        .expect("chart")
        .append_monotonic(
            "g",
            &MonotonicSlices::new(0.0, 1.0, &fresh),
            MonotonicAppend::sliding(),
        )
        .expect("append");
    let (x_min, x_max) = {
        let c = r.monotonic_chart_ref(id).expect("config").config();
        (c.bottom_x.min, c.bottom_x.max)
    };
    assert_eq!((x_min, x_max), (215_000.0, 395_000.0));
    assert_close(
        shown_y(&r, id),
        padded(&values, 215_000, 395_000),
        "after a sliding append",
    );

    // A resize reduces again at the new width and fits again.
    let all = MonotonicSlices::new(0.0, 1.0, &channels);
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic(
            "g",
            &all,
            MonotonicRange::X {
                min: 1_000.0,
                max: 2_000.0,
            },
        )
        .expect("zoom");
    let groups = [MonotonicGroupRef::new("g", &all)];
    r.monotonic_chart(id)
        .expect("chart")
        .resize(
            Rect {
                x: 0,
                y: 0,
                width: 900,
                height: 400,
            },
            None,
            None,
            &groups,
        )
        .expect("resize");
    assert_close(
        shown_y(&r, id),
        padded(&values, 1_000, 2_000),
        "after a resize",
    );
}

/// With `fit_y` on, the picture after a zoom is the picture of a plain
/// chart given that zoom and the fitted y range, at 1x and 2x: the fit is a
/// y range, nothing else of the draw changes.
#[test]
fn fit_y_draws_as_a_plain_chart_at_the_fitted_range() {
    let values = signal_values(0..200_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-9.0, 9.0));
    let id = r
        .register_monotonic_chart(config, vec![fitting(monotonic_series(1.0), true)])
        .expect("chart");
    let channels = [values.as_slice()];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    let zoom = MonotonicRange::X {
        min: 50_000.0,
        max: 60_000.0,
    };
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic("g", &source, zoom)
        .expect("zoom");
    let fitted = r.monotonic_chart_ref(id).expect("config").config().clone();
    let plain = r
        .register_monotonic_chart(fitted, vec![named_monotonic("p", 1.0)])
        .expect("plain");
    r.monotonic_chart(plain)
        .expect("plain")
        .set_monotonic("g", &source, zoom)
        .expect("plain zoom");
    assert_identical(
        &export(&mut r, id, 1.0).expect("fitted"),
        &export(&mut r, plain, 1.0).expect("plain"),
        "1x",
    );
    let groups = [MonotonicGroupRef::new("g", &source)];
    assert_identical(
        &export_with(&mut r, id, 2.0, &groups),
        &export_with(&mut r, plain, 2.0, &groups),
        "2x",
    );
}

/// Turning the fit on through `set_series` fits at once from the envelope
/// the chart holds, with no source; turning it off leaves the range where
/// it is. On an axis two groups share, the fit keeps both in view, the
/// other group's samples included, as `Autoscale` does (#618).
#[test]
fn fit_y_turns_on_without_a_source_and_covers_every_group_on_the_axis() {
    let values = signal_values(0..100_000);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-9.0, 9.0));
    let a = SeriesConfig::monotonic_line("a", "g", 0).color(BLUE);
    let b = SeriesConfig::monotonic_line("b", "h", 0).color(BLUE);
    let id = r
        .register_monotonic_chart(config, vec![a.clone(), b.clone()])
        .expect("chart");
    let low: Vec<f64> = values.iter().map(|v| v - 5.0).collect();
    let g = [values.as_slice()];
    let h = [low.as_slice()];
    let g_source = MonotonicSlices::new(0.0, 1.0, &g);
    let h_source = MonotonicSlices::new(0.0, 1.0, &h);
    r.monotonic_chart(id)
        .expect("chart")
        .set_monotonic_groups(
            &[
                MonotonicGroupRef::new("g", &g_source),
                MonotonicGroupRef::new("h", &h_source),
            ],
            MonotonicRange::X {
                min: 20_000.0,
                max: 40_000.0,
            },
        )
        .expect("both groups");
    assert_eq!(shown_y(&r, id), (-9.0, 9.0));
    r.monotonic_chart(id)
        .expect("chart")
        .set_series(vec![fitting(a.clone(), true), b.clone()])
        .expect("fit on");
    let (g_lo, g_hi) = padded(&values, 20_000, 40_000);
    let (h_lo, _) = padded(&low, 20_000, 40_000);
    let (lo, hi) = {
        let lo = low[20_000..=40_000]
            .iter()
            .copied()
            .fold(f64::MAX, f64::min);
        let hi = values[20_000..=40_000]
            .iter()
            .copied()
            .fold(f64::MIN, f64::max);
        let pad = (hi - lo) * 0.05;
        (lo - pad, hi + pad)
    };
    assert!(h_lo < g_lo && g_hi <= hi, "both groups matter");
    assert_close(shown_y(&r, id), (lo, hi), "fit on, both groups");
    r.monotonic_chart(id)
        .expect("chart")
        .set_series(vec![a, b])
        .expect("fit off");
    assert_close(shown_y(&r, id), (lo, hi), "fit off keeps the range");
}

/// `fit_y` is absent from the JSON while off and round-trips while on; the
/// series of one group fit alike (`MonotonicFitYMixed`).
#[test]
fn fit_y_round_trips_and_a_group_fits_alike() {
    let plain = SeriesConfig::monotonic_line("m", "g", 0);
    let json = serde_json::to_string(&plain).expect("json");
    assert!(!json.contains("fit_y"), "{json}");
    let on = fitting(plain.clone(), true);
    let json = serde_json::to_string(&on).expect("json");
    assert!(json.contains("\"fit_y\":true"), "{json}");
    let back: SeriesConfig = serde_json::from_str(&json).expect("parse");
    assert_eq!(back, on);
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, 1.0), (-1.6, 1.6));
    let other = SeriesConfig::monotonic_line("n", "g", 0);
    let mixed = r.register_monotonic_chart(config, vec![on, other]);
    assert!(
        matches!(
            mixed,
            Err(FiggyError::InvalidSeriesConfig {
                kind: renderer::RuleKind::MonotonicFitYMixed,
                ..
            })
        ),
        "{mixed:?}"
    );
}

// ---------------------------------------------------------------------------
// Highlighted rows (#651)
// ---------------------------------------------------------------------------

/// The image columns where `a` and `b` differ.
fn differing_columns(a: &RasterImage, b: &RasterImage) -> Vec<u32> {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let w = a.width as usize;
    (0..a.width)
        .filter(|&x| {
            (0..a.height as usize).any(|y| {
                let i = (y * w + x as usize) * 4;
                a.rgba[i..i + 4] != b.rgba[i..i + 4]
            })
        })
        .collect()
}

/// Two monotonic charts of `values` on one renderer, one plain and one
/// highlighting row set `rows`: `(renderer, plain, highlighted)`.
fn highlight_pair(values: &[f64]) -> (Renderer, MonotonicChartId, MonotonicChartId) {
    let mut r = renderer();
    let config = bare_config(600, 300, (0.0, (values.len() - 1) as f64), (-1.6, 1.6));
    let plain = r
        .register_monotonic_chart(config.clone(), vec![monotonic_series(1.0)])
        .expect("plain chart");
    let lit = r
        .register_monotonic_chart(
            config,
            vec![named_monotonic("h", 1.0).with_highlight_rows(Some("rows".into()))],
        )
        .expect("highlighted chart");
    set(&mut r, plain, values, 0.0, 1.0);
    set(&mut r, lit, values, 0.0, 1.0);
    (r, plain, lit)
}

fn image_at(r: &mut Renderer, id: MonotonicChartId, scale: f32, values: &[f64]) -> RasterImage {
    if scale == 1.0 {
        return export(r, id, scale).expect("export");
    }
    let channels = [values];
    let source = MonotonicSlices::new(0.0, 1.0, &channels);
    export_with(r, id, scale, &[MonotonicGroupRef::new("g", &source)])
}

/// A highlighted sample paints the envelope span of the pixel column that
/// holds it, in the stroke's width plus the selection outline, and nothing
/// else changes: sparse and dense views, at 1x and 2x.
#[test]
fn highlighted_samples_paint_their_pixel_columns() {
    for n in [600usize, 200_000] {
        let values = signal_values(0..n);
        let (mut r, plain, lit) = highlight_pair(&values);
        let rows = [(n / 6) as u32, (n * 2 / 3) as u32];
        r.upsert_row_set("rows", &RowSetSource { rows: &&rows[..] })
            .expect("row set");
        for scale in [1.0f32, 2.0] {
            let base = image_at(&mut r, plain, scale, &values);
            let lit_image = image_at(&mut r, lit, scale, &values);
            harness::save(&format!("monotonic-highlight-{n}-{scale}x"), &lit_image);
            let columns = differing_columns(&base, &lit_image);
            let half = base.width / 2;
            let (left, right): (Vec<u32>, Vec<u32>) = columns.iter().partition(|&&x| x < half);
            for (cluster, what) in [(&left, "first"), (&right, "second")] {
                assert!(
                    !cluster.is_empty(),
                    "n {n} at {scale}x: {what} sample unpainted"
                );
                let span = cluster.last().unwrap() - cluster.first().unwrap() + 1;
                assert!(
                    span as f32 <= 12.0 * scale,
                    "n {n} at {scale}x: {what} sample paints {span} columns: {cluster:?}"
                );
            }
            // The clusters sit where the samples are: a sixth and two thirds
            // of the way along the plot.
            let (a, b) = (left[0] as f32, right[0] as f32);
            let ratio = (b - a) / base.width as f32;
            assert!(
                (0.35..0.55).contains(&ratio),
                "n {n} at {scale}x: clusters at {a} and {b}"
            );
        }
    }
}

/// Rows past the series and an empty set draw nothing; a row set write
/// redraws the charts that name it.
#[test]
fn highlighted_rows_past_the_samples_draw_nothing() {
    let values = signal_values(0..5_000);
    let (mut r, plain, lit) = highlight_pair(&values);
    let base = export(&mut r, plain, 1.0).expect("plain");
    let past = [5_000u32, 70_000, u32::MAX];
    r.upsert_row_set("rows", &RowSetSource { rows: &&past[..] })
        .expect("row set");
    assert_identical(
        &base,
        &export(&mut r, lit, 1.0).unwrap(),
        "rows past the samples",
    );
    let some = [2_500u32];
    r.upsert_row_set("rows", &RowSetSource { rows: &&some[..] })
        .expect("row set");
    assert!(
        differing(&base, &export(&mut r, lit, 1.0).unwrap()) > 0,
        "a row set write redraws"
    );
    let empty: [u32; 0] = [];
    r.upsert_row_set("rows", &RowSetSource { rows: &&empty[..] })
        .expect("row set");
    assert_identical(&base, &export(&mut r, lit, 1.0).unwrap(), "an empty set");
}

/// Every row of a set larger than any count the code once capped draws
/// (rule 10): all of a dense series' samples highlighted cover its line.
#[test]
fn every_highlighted_row_draws() {
    let n = 300_000usize;
    let values = signal_values(0..n);
    let (mut r, plain, lit) = highlight_pair(&values);
    let all: Vec<u32> = (0..n as u32).collect();
    r.upsert_row_set("rows", &RowSetSource { rows: &all })
        .expect("row set");
    let base = export(&mut r, plain, 1.0).expect("plain");
    let lit_image = export(&mut r, lit, 1.0).expect("highlighted");
    // Every column the blue line paints is covered by the highlight.
    let blue = |x: u32, y: u32| {
        let i = ((y * base.width + x) * 4) as usize;
        let p = &base.rgba[i..i + 4];
        p[3] > 0 && p[2] > 120 && p[0] < 80
    };
    let line_columns: Vec<u32> = (0..base.width)
        .filter(|&x| (0..base.height).any(|y| blue(x, y)))
        .collect();
    let changed = differing_columns(&base, &lit_image);
    let missing = line_columns
        .iter()
        .filter(|x| changed.binary_search(x).is_err())
        .count();
    assert!(
        line_columns.len() > 400,
        "{} line columns",
        line_columns.len()
    );
    assert_eq!(missing, 0, "every column of the line is highlighted");
}

/// What the screen shows of registered chart `id` through a view made now.
fn shown_full(r: &mut Renderer, id: ChartId) -> RasterImage {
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

/// The screen draws a monotonic stroke against the full line as the
/// export does (#999), through each panel's cached display: on an Apple
/// GPU (and with `FIGGY_TEST_FOUR_PASS=on` anywhere) four 1-sample passes
/// averaged, where each fragment stands for its pass's one sample, and a
/// 4x composite elsewhere. Dense and sparse views, a hairline and a 3 px
/// stroke.
#[test]
fn the_screen_draws_the_stroke_as_the_export_does() {
    for (n, width) in [
        (200_000usize, 1.0f32),
        (200_000, 3.0),
        (1_500, 1.0),
        (1_500, 3.0),
    ] {
        let values = signal_values(0..n);
        let config = bare_config(600, 300, (0.0, (n - 1) as f64), (-1.6, 1.6));
        let mut p = pair(config, &values, 0.0, 1.0, width);
        let full = shown_full(&mut p.r, p.full);
        let monotonic = shown_fresh(&mut p.r, p.monotonic);
        let what = format!("screen, {n} samples, w{width}");
        if n > 100_000 {
            assert_within_one_pixel(&full, &monotonic, &what);
        } else {
            assert_stroke_within_full(&full, &monotonic, &what);
        }
    }
}

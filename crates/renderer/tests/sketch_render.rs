//! End-to-end pixel verification of the hand-drawn ("sketch") render mode
//! using only the public renderer API and the headless `export_rgba`
//! path.
//!
//! House pattern (mirrors the in-crate GPU tests): every test builds its own
//! renderer on a shared device. GPU initialization failures fail the suite.
//!
//! Attribution strategy: in sketch mode the black deco layer (axes, ticks,
//! titles) wobbles too, so a whole-image diff cannot attribute divergence to
//! the GPU data layer. Each data series therefore gets a saturated primary
//! color (line = red, scatter = green, errorbar = blue) on disjoint y-bands,
//! and assertions filter pixels by color class — black deco ink never
//! matches any class predicate.
//!
//! JSON default round-trip coverage is not duplicated here; it lives in
//! `draw_style_serde_tests` in
//! `crates/model/src/config.rs` (a_document_without_the_additive_keys_parses_to_their_defaults,
//! sketch_tag_alone_yields_all_defaults,
//! partial_sketch_fields_fill_remaining_defaults,
//! sketch_round_trips_with_inline_fields,
//! explicit_precise_mode_deserializes_to_precise).

use test_gpu::BlockOn as _;
#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::{BLUE, GREEN, RED, col as col_f64, is_blue_ink as is_blue, is_green_ink as is_green};
use test_gpu::shared_device;

use renderer::config::{DrawStyle, SketchOptions};
use renderer::layout::{ChartArea, Rect};
use renderer::line::LineStylePreset;
use renderer::{
    Chart, Color, DataErrorBarStyleConfig, DataLineStyleConfig, DataRenderType,
    DataScatterStyleConfig, ErrorRef, RasterImage, Renderer, RendererDevice, ScatterShape,
    SeriesConfig,
};

// ───────────────────────── plumbing / fixtures ─────────────────────────

/// Headless renderer. Initialization failures panic; the optional return type
/// is retained for the existing fixtures.
fn try_renderer() -> Option<Renderer> {
    let (device, queue) = shared_device();
    Some(
        Renderer::try_new(
            RendererDevice::new(device, queue).expect("figgy poll thread"),
            wgpu::TextureFormat::Bgra8Unorm,
            4 * 1024 * 1024,
        )
        .expect("renderer init"),
    )
}

/// Chart with grid and legend off: the only non-data ink left is the black
/// axis/tick/title deco, which no color-class predicate matches.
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
    Chart::new(config)
}

fn line_series(id: &str, x: &str, y: &str, color: Color, style: LineStylePreset) -> SeriesConfig {
    SeriesConfig {
        series_id: id.into(),
        source_id: None,
        label: None,
        x_column: x.into(),
        y_column: y.into(),
        z_column: None,
        render_type: DataRenderType::Xy(renderer::data_config::XySeries {
            scatter: None,
            line: Some(
                DataLineStyleConfig::new()
                    .with_line_style(style)
                    .with_line_color(color)
                    .with_line_width(2.0)
                    .with_fill(None)
                    .with_fill_color(None)
                    .with_interpolation(renderer::data_config::LineInterpolation::Linear),
            ),
            errors: None,
            stem: None,
        }),
    }
}

fn scatter_series(id: &str, x: &str, y: &str, color: Color) -> SeriesConfig {
    SeriesConfig {
        series_id: id.into(),
        source_id: None,
        label: None,
        x_column: x.into(),
        y_column: y.into(),
        z_column: None,
        render_type: DataRenderType::Xy(renderer::data_config::XySeries {
            scatter: Some(
                DataScatterStyleConfig::new()
                    .with_point_color(color)
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(7.0)
                    .with_point_style_table(None)
                    .with_point_style_index_column(None)
                    .with_point_style_overrides(None)
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            ),
            line: None,
            errors: None,
            stem: None,
        }),
    }
}

/// Y-errorbar series whose anchor markers are fully transparent — the bars
/// (and caps) are the only ink, so `color` isolates the errorbar pipeline.
fn errorbar_series(id: &str, x: &str, y: &str, err: &str, color: Color) -> SeriesConfig {
    SeriesConfig {
        series_id: id.into(),
        source_id: None,
        label: None,
        x_column: x.into(),
        y_column: y.into(),
        z_column: None,
        render_type: DataRenderType::Xy(renderer::data_config::XySeries {
            scatter: Some(
                DataScatterStyleConfig::new()
                    .with_point_color(Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    })
                    .with_point_shape(ScatterShape::CircleFilled)
                    .with_point_size(3.0)
                    .with_point_style_table(None)
                    .with_point_style_index_column(None)
                    .with_point_style_overrides(None)
                    .with_point_color_map(None)
                    .with_point_size_map(None),
            ),
            line: None,
            errors: Some(renderer::data_config::ErrorBars {
                x: None,
                y: Some(ErrorRef::Symmetric { column: err.into() }),
                style: DataErrorBarStyleConfig::new()
                    .with_error_bar_color(color)
                    .with_error_bar_width(2.0)
                    .with_error_bar_cap_size(4.0)
                    .with_cap_width(2.0)
                    .with_error_bar_style_table(None)
                    .with_error_bar_style_index_column(None)
                    .with_error_bar_style_overrides(None),
            }),
            stem: None,
        }),
    }
}

/// Registers all combined-fixture columns on `r` and returns a 640×480 chart
/// plus three series on disjoint y-bands:
///   red sine line   y ∈ [0.5, 1.1]
///   green markers   y ∈ [-0.2, 0.2]
///   blue errorbars  y ∈ [-1.05, -0.35]
/// Bands are ≥ 30 px apart so a ±few-px wobble can never mix color classes.
fn build_combined(r: &mut Renderer) -> (Chart, Vec<SeriesConfig>) {
    let n = 257;
    let period = 628.0_f64 / 100.0;
    let lx: Vec<f64> = (0..n).map(|i| i as f64 * period / (n - 1) as f64).collect();
    let ly: Vec<f64> = lx.iter().map(|x| 0.8 + 0.3 * x.sin()).collect();
    let m = 33;
    let sx: Vec<f64> = (0..m)
        .map(|i| 0.15 + i as f64 * 6.0 / (m - 1) as f64)
        .collect();
    let sy: Vec<f64> = sx.iter().map(|x| 0.2 * (x * 1.3).cos()).collect();
    let ey: Vec<f64> = sx.iter().map(|x| -0.7 + 0.2 * (x * 0.9).sin()).collect();
    let ee: Vec<f64> = vec![0.15; m];
    r.add_column("lx", &col_f64(lx)).unwrap();
    r.add_column("ly", &col_f64(ly)).unwrap();
    r.add_column("sx", &col_f64(sx)).unwrap();
    r.add_column("sy", &col_f64(sy)).unwrap();
    r.add_column("ey", &col_f64(ey)).unwrap();
    r.add_column("ee", &col_f64(ee)).unwrap();

    let mut chart = bare_chart(640, 480);
    chart.set_x_range(0.0, 6.5);
    chart.set_y_range(-1.2, 1.2);

    let series = vec![
        line_series("line", "lx", "ly", RED, LineStylePreset::Solid),
        scatter_series("scatter", "sx", "sy", GREEN),
        errorbar_series("errbar", "sx", "ey", "ee", BLUE),
    ];
    (chart, series)
}

// ───────────────────────── pixel-class helpers ─────────────────────────

fn is_red(p: &[u8]) -> bool {
    p[3] > 16 && p[0] > 120 && p[1] < 90 && p[2] < 90
}
type PixelPredicate = fn(&[u8]) -> bool;

struct PixelClass {
    name: &'static str,
    predicate: PixelPredicate,
    min_ink: usize,
}

const CLASSES: [PixelClass; 3] = [
    PixelClass {
        name: "line(red)",
        predicate: is_red,
        min_ink: 300,
    },
    PixelClass {
        name: "scatter(green)",
        predicate: is_green,
        min_ink: 200,
    },
    PixelClass {
        name: "errorbar(blue)",
        predicate: is_blue,
        min_ink: 300,
    },
];

fn count_class(img: &RasterImage, pred: PixelPredicate) -> usize {
    img.rgba.chunks_exact(4).filter(|p| pred(p)).count()
}

/// Pixels that belong to `pred`'s color class in at least one image AND whose
/// RGBA bytes differ between the two — i.e. that class's ink actually moved.
fn class_diff(a: &RasterImage, b: &RasterImage, pred: PixelPredicate) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height), "image dims");
    a.rgba
        .chunks_exact(4)
        .zip(b.rgba.chunks_exact(4))
        .filter(|(pa, pb)| (pred(pa) || pred(pb)) && pa != pb)
        .count()
}

/// Byte-equality assert that prints a one-line locus instead of two
/// megabyte-sized vectors on failure.
fn assert_bytes_eq(a: &RasterImage, b: &RasterImage, what: &str) {
    assert_eq!((a.width, a.height), (b.width, b.height), "{what}: dims");
    if a.rgba != b.rgba {
        let i = a
            .rgba
            .iter()
            .zip(&b.rgba)
            .position(|(x, y)| x != y)
            .unwrap();
        let px = i / 4;
        let (x, y) = (px % a.width as usize, px / a.width as usize);
        panic!(
            "{what}: first byte diff at offset {i} (pixel {x},{y} ch {}): {} vs {}",
            i % 4,
            a.rgba[i],
            b.rgba[i]
        );
    }
}

// ───────────────────────────── the tests ─────────────────────────────

/// Divergence contract. Same data, sketch `None` vs `Some(default)`:
/// the whole image differs AND each data primitive's own color class
/// differs (so line, scatter and errorbar wobble are each individually
/// proven, not masked by the deco-layer wobble). A vanish guard pins the
/// sketch ink quantity to the same order of magnitude as precise ink —
/// "differs because the series disappeared" cannot pass. Then the same
/// precise-vs-sketch comparison is repeated on single-series charts for
/// unambiguous per-pipeline attribution.
#[test]
fn sketch_diverges_from_precise() {
    let Some(mut r) = try_renderer() else { return };
    let (mut chart, series) = build_combined(&mut r);

    let img_p = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());
    let img_s = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();

    assert!(
        img_p.rgba != img_s.rgba,
        "sketch(default) export is pixel-identical to precise export"
    );
    for PixelClass {
        name,
        predicate: pred,
        min_ink,
    } in CLASSES
    {
        let (cp, cs) = (count_class(&img_p, pred), count_class(&img_s, pred));
        assert!(cp > min_ink, "{name}: precise ink missing ({cp} px)");
        assert!(cs > min_ink, "{name}: sketch ink missing ({cs} px)");
        assert!(
            cs * 2 >= cp && cp * 2 >= cs,
            "{name}: sketch ink quantity implausible (precise {cp} px vs sketch {cs} px)"
        );
        let d = class_diff(&img_p, &img_s, pred);
        assert!(
            d > 0,
            "{name}: ink identical under sketch — wobble not applied"
        );
    }

    // Single-series isolation: one chart per primitive, fresh precise/sketch
    // pair each, diff restricted to that primitive's color class.
    struct SingleSeriesCase {
        config: SeriesConfig,
        predicate: PixelPredicate,
        name: &'static str,
        min_ink: usize,
    }
    let singles = [
        SingleSeriesCase {
            config: line_series("only_l", "lx", "ly", RED, LineStylePreset::Solid),
            predicate: is_red,
            name: "line-only",
            min_ink: 300,
        },
        SingleSeriesCase {
            config: scatter_series("only_s", "sx", "sy", GREEN),
            predicate: is_green,
            name: "scatter-only",
            min_ink: 200,
        },
        SingleSeriesCase {
            config: errorbar_series("only_e", "sx", "ey", "ee", BLUE),
            predicate: is_blue,
            name: "errorbar-only",
            min_ink: 300,
        },
    ];
    for SingleSeriesCase {
        config: cfg,
        predicate: pred,
        name,
        min_ink,
    } in singles
    {
        let mut chart = bare_chart(640, 480);
        chart.set_x_range(0.0, 6.5);
        chart.set_y_range(-1.2, 1.2);
        let one = [cfg];
        let p = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &one),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
            .unwrap();
        chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());
        let s = r
            .export_rgba(
                renderer::ExportSource::chart(&chart, &one),
                renderer::ExportOptions::panel(1.0),
            )
            .block_on()
            .unwrap();
        let (cp, cs) = (count_class(&p, pred), count_class(&s, pred));
        assert!(cp > min_ink, "{name}: precise ink missing ({cp} px)");
        assert!(cs > min_ink, "{name}: sketch ink missing ({cs} px)");
        let d = class_diff(&p, &s, pred);
        assert!(
            d > 0,
            "{name}: ink identical under sketch — wobble not applied"
        );
    }
}

/// Determinism contract. Identical config + data must export
/// byte-identical pixels: twice from the same renderer (no per-frame
/// randomness / time dependence) and once from a freshly built renderer
/// with the same column insertion order (no hidden instance state).
#[test]
fn sketch_is_deterministic() {
    let Some(mut r) = try_renderer() else { return };
    let (mut chart, series) = build_combined(&mut r);
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());

    let a = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let b = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    assert_bytes_eq(&a, &b, "same renderer, repeated sketch export");

    let Some(mut r2) = try_renderer() else { return };
    let (mut chart2, series2) = build_combined(&mut r2);
    chart2.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());
    let c = r2
        .export_rgba(
            renderer::ExportSource::chart(&chart2, &series2),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    assert_bytes_eq(&a, &c, "fresh renderer instance, identical inputs");
}

/// Seed-separation contract. Seed 0 vs seed 1 must change the pixels,
/// and must change them within EVERY data primitive's color class (each
/// GPU sketch entry consumes the global seed).
#[test]
fn sketch_seed_separates() {
    let Some(mut r) = try_renderer() else { return };
    let (mut chart, series) = build_combined(&mut r);

    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions {
        seed: 0,
        ..SketchOptions::default()
    });
    let s0 = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions {
        seed: 1,
        ..SketchOptions::default()
    });
    let s1 = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();

    assert!(
        s0.rgba != s1.rgba,
        "seed 0 and seed 1 produced identical exports"
    );
    for PixelClass {
        name,
        predicate: pred,
        ..
    } in CLASSES
    {
        let d = class_diff(&s0, &s1, pred);
        assert!(
            d > 0,
            "{name}: seed change did not affect this primitive's ink"
        );
    }
}

/// Amplitude-bound contract. A horizontal line (the wobble displacement is
/// perpendicular to the path, i.e. purely vertical here) drawn with
/// amplitude A = 3 px must keep its ink rows within the PRECISE export's ink
/// row span ± (A + 2 px AA slack). Scanned only across data-area-interior
/// columns so axis-adjacent end caps and deco ink stay out of the window
/// (deco is black and color-filtered anyway).
#[test]
fn sketch_amplitude_is_bounded() {
    let Some(mut r) = try_renderer() else { return };
    let n = 129;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    let ys: Vec<f64> = vec![0.5; n];
    r.add_column("hx", &col_f64(xs)).unwrap();
    r.add_column("hy", &col_f64(ys)).unwrap();

    let mut chart = bare_chart(640, 480);
    chart.set_x_range(0.0, 1.0);
    chart.set_y_range(0.0, 1.0);
    let series = [line_series("h", "hx", "hy", RED, LineStylePreset::Solid)];

    let img_p = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let da = chart.config().data_area().unwrap().0;
    let (x0, x1) = ((da.x + 8) as usize, (da.x + da.width - 8) as usize);

    let red_rows = |img: &RasterImage| -> Option<(usize, usize)> {
        let w = img.width as usize;
        let mut span: Option<(usize, usize)> = None;
        for y in 0..img.height as usize {
            for x in x0..x1 {
                if is_red(&img.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4]) {
                    span = Some(match span {
                        Some((lo, hi)) => (lo.min(y), hi.max(y)),
                        None => (y, y),
                    });
                }
            }
        }
        span
    };

    let (pmin, pmax) = red_rows(&img_p).expect("precise horizontal line drew no ink");

    const AMP: f32 = 3.0;
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions {
        amplitude_px: AMP,
        ..SketchOptions::default()
    });
    let img_s = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let (smin, smax) = red_rows(&img_s).expect("sketch horizontal line drew no ink");

    // The sketch pass must still wobble (guards a vacuous bound pass)…
    assert!(
        class_diff(&img_p, &img_s, is_red) > 0,
        "sketch line ink identical to precise — amplitude test is vacuous"
    );
    // …but never beyond amplitude + AA slack.
    let slack = (AMP + 2.0).ceil() as i64; // = 5 px
    assert!(
        smin as i64 >= pmin as i64 - slack && smax as i64 <= pmax as i64 + slack,
        "wobble exceeded amplitude bound: precise rows {pmin}..={pmax}, \
         sketch rows {smin}..={smax}, allowed slack ±{slack} px (A={AMP} + 2 AA)"
    );
}

/// NaN-gap contract. A horizontal line with a NaN band over
/// x ∈ [0.40, 0.45) exported in sketch mode must leave the gap's interior
/// columns ink-free (caps may narrow the gap by ~line-width, so the probe
/// stays 5 px inside each edge), while both sides still draw.
#[test]
fn sketch_preserves_nan_gaps() {
    let Some(mut r) = try_renderer() else { return };
    let n = 4001;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
    let ys: Vec<f64> = xs
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            if (0.40..0.45).contains(&x) {
                f64::NAN
            } else {
                // Tiny ripple keeps the column non-degenerate (min < max).
                0.5 + if i % 2 == 0 { 0.0008 } else { -0.0008 }
            }
        })
        .collect();
    r.add_column("gx", &col_f64(xs)).unwrap();
    r.add_column("gy", &col_f64(ys)).unwrap();

    let mut chart = bare_chart(800, 400);
    chart.set_x_range(0.0, 1.0);
    chart.set_y_range(-0.1, 1.1);
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());
    let series = [line_series("gap", "gx", "gy", RED, LineStylePreset::Solid)];
    let img = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &series),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();

    let (w, h) = (img.width as usize, img.height as usize);
    let red_cols: Vec<usize> = (0..w)
        .filter(|&x| (0..h).any(|y| is_red(&img.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4])))
        .collect();
    assert!(!red_cols.is_empty(), "sketch line drew no ink at all");

    let da = chart.config().data_area().unwrap().0;
    let to_px = |v: f64| da.x as f64 + v * da.width as f64;
    let (gap_a, gap_b) = (to_px(0.40), to_px(0.45));
    let (probe_a, probe_b) = ((gap_a + 5.0) as usize, (gap_b - 5.0) as usize);
    let leaked: Vec<&usize> = red_cols
        .iter()
        .filter(|&&x| x >= probe_a && x <= probe_b)
        .collect();
    assert!(
        leaked.is_empty(),
        "sketch bridged the NaN gap: line ink at columns {leaked:?} inside probe \
         ({probe_a}..{probe_b})"
    );
    assert!(
        red_cols.iter().any(|&x| (x as f64) < gap_a - 2.0),
        "left of NaN gap missing"
    );
    assert!(
        red_cols.iter().any(|&x| (x as f64) > gap_b + 2.0),
        "right of NaN gap missing"
    );
}

/// Dash-composition contract. The same sine line exported in
/// sketch mode as Solid vs Dash([8,4]): the dashed variant must draw
/// strictly less ink (gaps exist → < 85 % of solid) but still most of the
/// curve (> 25 % of solid — the wobbled dash phase didn't erase the line).
#[test]
fn sketch_composes_with_dash() {
    let Some(mut r) = try_renderer() else { return };
    let n = 512;
    let period = 628.0_f64 / 100.0;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 * period / (n - 1) as f64).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
    r.add_column("dx", &col_f64(xs)).unwrap();
    r.add_column("dy", &col_f64(ys)).unwrap();

    let mut chart = bare_chart(640, 480);
    chart.set_x_range(0.0, 6.5);
    chart.set_y_range(-1.2, 1.2);
    chart.config_mut().draw_style = DrawStyle::Sketch(SketchOptions::default());

    let solid = [line_series("ds", "dx", "dy", RED, LineStylePreset::Solid)];
    let img_solid = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &solid),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();
    let dashed = [line_series("dd", "dx", "dy", RED, LineStylePreset::Dash)];
    let img_dash = r
        .export_rgba(
            renderer::ExportSource::chart(&chart, &dashed),
            renderer::ExportOptions::panel(1.0),
        )
        .block_on()
        .unwrap();

    let (cs, cd) = (
        count_class(&img_solid, is_red),
        count_class(&img_dash, is_red),
    );
    assert!(cs > 300, "sketch solid line missing ({cs} px)");
    assert!(cd > 0, "sketch+dash drew nothing — dash erased the line");
    assert!(
        cd * 20 < cs * 17,
        "sketch+dash shows no gaps: dashed {cd} px vs solid {cs} px (expected < 85 %)"
    );
    assert!(
        cd * 4 > cs,
        "sketch+dash nearly empty: dashed {cd} px vs solid {cs} px (expected > 25 %)"
    );
}

/// A noisy nonpositive sample creates a gap, exactly like an explicitly masked
/// sample. In particular it must not become a line down to the log-axis edge,
/// advance dash phase, or seed Milkyway stars along the missing segments.
#[test]
fn logarithmic_lines_mask_nonpositive_samples_in_every_draw_style() {
    use renderer::config::{AxisScale, ConstellationOptions, MilkywayOptions};
    for log_x in [false, true] {
        for draw_style in [
            DrawStyle::Precise,
            DrawStyle::Sketch(SketchOptions::default()),
            DrawStyle::Milkyway(MilkywayOptions::default()),
            DrawStyle::Constellation(ConstellationOptions::default()),
        ] {
            let Some(mut r) = try_renderer() else { return };
            let positions = vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
            let noisy = vec![1.0, 3.0, -2.0, 0.0, 2.0, 5.0, 8.0, 12.0];
            let masked = vec![1.0, 3.0, f64::NAN, f64::NAN, 2.0, 5.0, 8.0, 12.0];
            r.add_column("position", &col_f64(positions)).unwrap();
            r.add_column("noisy", &col_f64(noisy)).unwrap();
            r.add_column("masked", &col_f64(masked)).unwrap();
            let mut chart = bare_chart(480, 320);
            chart.config_mut().draw_style = draw_style.clone();
            if log_x {
                chart.set_x_range(0.5, 20.0);
                chart.set_y_range(-0.5, 7.5);
                chart.config_mut().bottom_x.scale = AxisScale::Logarithmic;
            } else {
                chart.set_x_range(-0.5, 7.5);
                chart.set_y_range(0.5, 20.0);
                chart.config_mut().left_y.scale = AxisScale::Logarithmic;
            }
            for preset in [LineStylePreset::Solid, LineStylePreset::Dash] {
                let series = |values| {
                    let (x, y) = if log_x {
                        (values, "position")
                    } else {
                        ("position", values)
                    };
                    let mut series = line_series("signal", x, y, RED, preset);
                    if matches!(draw_style, DrawStyle::Constellation(_)) {
                        let DataRenderType::Xy(renderer::data_config::XySeries {
                            scatter: None,
                            line: Some(line),
                            errors: None,
                            ..
                        }) = series.render_type
                        else {
                            unreachable!()
                        };
                        let DataRenderType::Xy(renderer::data_config::XySeries {
                            scatter: Some(scatter),
                            line: None,
                            errors: None,
                            ..
                        }) = scatter_series("signal", x, y, RED).render_type
                        else {
                            unreachable!()
                        };
                        series.render_type = DataRenderType::Xy(renderer::data_config::XySeries {
                            scatter: Some(scatter),
                            line: Some(line),
                            errors: None,
                            stem: None,
                        });
                    }
                    series
                };
                let actual = r
                    .export_rgba(
                        renderer::ExportSource::chart(&chart, &[series("noisy")]),
                        renderer::ExportOptions::panel(1.0),
                    )
                    .block_on()
                    .unwrap();
                let expected = r
                    .export_rgba(
                        renderer::ExportSource::chart(&chart, &[series("masked")]),
                        renderer::ExportOptions::panel(1.0),
                    )
                    .block_on()
                    .unwrap();
                assert_bytes_eq(
                    &actual,
                    &expected,
                    "logarithmic noise must leave a masked gap",
                );
                let blank = r
                    .export_rgba(
                        renderer::ExportSource::chart(&chart, &[]),
                        renderer::ExportOptions::panel(1.0),
                    )
                    .block_on()
                    .unwrap();
                assert!(
                    actual.rgba != blank.rgba,
                    "positive segments must remain visible; log_x={log_x}, style={draw_style:?}, preset={preset:?}; alpha={}",
                    actual.rgba.chunks_exact(4).filter(|p| p[3] > 0).count()
                );
            }
        }
    }
}

/// A log range containing the shader's historical 1e-30 clamp catches the
/// otherwise hidden bug where zero/negative markers reappear at that floor.
#[test]
fn logarithmic_scatter_masks_nonpositive_samples_below_old_clamp_floor() {
    use renderer::config::{AxisScale, ConstellationOptions};
    for log_x in [false, true] {
        for draw_style in [
            DrawStyle::Precise,
            DrawStyle::Sketch(SketchOptions::default()),
            DrawStyle::Constellation(ConstellationOptions::default()),
        ] {
            let Some(mut r) = try_renderer() else { return };
            r.add_column("position", &col_f64(vec![1.0, 2.0, 3.0, 4.0]))
                .unwrap();
            r.add_column("noisy", &col_f64(vec![0.0, -1.0, 1e-30, 4e-30]))
                .unwrap();
            r.add_column("masked", &col_f64(vec![f64::NAN, f64::NAN, 1e-30, 4e-30]))
                .unwrap();
            let mut chart = bare_chart(480, 320);
            chart.config_mut().draw_style = draw_style.clone();
            if log_x {
                chart.set_x_range(1e-31, 1e-29);
                chart.set_y_range(0.0, 5.0);
                chart.config_mut().bottom_x.scale = AxisScale::Logarithmic;
            } else {
                chart.set_x_range(0.0, 5.0);
                chart.set_y_range(1e-31, 1e-29);
                chart.config_mut().left_y.scale = AxisScale::Logarithmic;
            }
            let series = |values| {
                let (x, y) = if log_x {
                    (values, "position")
                } else {
                    ("position", values)
                };
                let mut series = scatter_series("signal", x, y, GREEN);
                if matches!(draw_style, DrawStyle::Constellation(_)) {
                    let DataRenderType::Xy(renderer::data_config::XySeries {
                        scatter: Some(scatter),
                        line: None,
                        errors: None,
                        ..
                    }) = series.render_type
                    else {
                        unreachable!()
                    };
                    let DataRenderType::Xy(renderer::data_config::XySeries {
                        scatter: None,
                        line: Some(line),
                        errors: None,
                        ..
                    }) = line_series("signal", x, y, GREEN, LineStylePreset::Solid).render_type
                    else {
                        unreachable!()
                    };
                    series.render_type = DataRenderType::Xy(renderer::data_config::XySeries {
                        scatter: Some(scatter),
                        line: Some(line),
                        errors: None,
                        stem: None,
                    });
                }
                series
            };
            let actual = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &[series("noisy")]),
                    renderer::ExportOptions::panel(1.0),
                )
                .block_on()
                .unwrap();
            let expected = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &[series("masked")]),
                    renderer::ExportOptions::panel(1.0),
                )
                .block_on()
                .unwrap();
            assert_bytes_eq(&actual, &expected, "nonpositive log markers must be masked");
            let blank = r
                .export_rgba(
                    renderer::ExportSource::chart(&chart, &[]),
                    renderer::ExportOptions::panel(1.0),
                )
                .block_on()
                .unwrap();
            assert!(
                actual.rgba != blank.rgba,
                "positive markers must remain visible; log_x={log_x}, style={draw_style:?}; alpha={}",
                actual.rgba.chunks_exact(4).filter(|p| p[3] > 0).count()
            );
        }
    }
}

/// The sketch chart's text in the four styles (#525): each (bold, italic)
/// RichText style draws with its own Dewdrop Pen face, an italic segment
/// included, and a title mixing all four exports as PNG at 1x and 2x.
#[test]
fn sketch_text_draws_each_style_in_its_own_handwritten_face() {
    let Some(mut r) = try_renderer() else { return };
    const STYLES: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];
    let titled = |styles: &[(bool, bool)], draw_style: DrawStyle| {
        let mut chart = bare_chart(480, 240);
        let mut segments = Vec::new();
        for &(bold, italic) in styles {
            let mut run = renderer::text::rich_segments_from_text("Agile 42 ");
            for segment in &mut run {
                segment.bold = bold;
                segment.italic = italic;
            }
            segments.extend(run);
        }
        let config = chart.config_mut();
        config.chart_title.text.segments = segments;
        config.chart_title.text.font_size = 22.0;
        config.draw_style = draw_style;
        chart
    };
    let sketch = || DrawStyle::Sketch(SketchOptions::default());
    for scale in [1.0f32, 2.0] {
        let export = |r: &mut Renderer, chart: &Chart| {
            r.export_rgba(
                renderer::ExportSource::chart(chart, &[]),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap()
        };
        let images: Vec<RasterImage> = STYLES
            .iter()
            .map(|style| export(&mut r, &titled(&[*style], sketch())))
            .collect();
        for (i, a) in images.iter().enumerate() {
            for (j, b) in images.iter().enumerate().skip(i + 1) {
                assert!(
                    a.rgba != b.rgba,
                    "{scale}x: styles {:?} and {:?} draw alike",
                    STYLES[i],
                    STYLES[j]
                );
            }
        }
        let mixed = titled(&STYLES, sketch());
        let png = r
            .export_png(
                renderer::ExportSource::chart(&mixed, &[]),
                renderer::ExportOptions::panel(scale),
            )
            .block_on()
            .unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{scale}x");
        let rgba = export(&mut r, &mixed);
        assert_eq!(
            (rgba.width, rgba.height),
            ((480.0 * scale) as u32, (240.0 * scale) as u32)
        );
        assert!(images.iter().all(|one| one.rgba != rgba.rgba));
    }
}

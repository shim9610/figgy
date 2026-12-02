//! The dashboard theme families, light (#527) and dark (#530), and their
//! optional face, Figgy Dashboard Sans (#527).
//!
//! The same tests run with and without the `font-dashboard` Cargo feature:
//! - with it, the four weights resolve by their family names, every figure
//!   of the tick labels shares one advance, and a dashboard-themed chart
//!   draws its texts in those faces (its image differs from the same chart
//!   with the typeface taken out), as PNG at 1x and 2x, in both families;
//! - without it, the family names fall back like any unknown family: they
//!   are not available, the same chart exports as PNG at 1x and 2x without
//!   an error, and its image is the image of the chart without the
//!   typeface, drawn in the default face.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::headless_renderer;

use renderer::text::RichText;
use renderer::text_render::font_family_available;
use renderer::theme::{ChartKind, ThemeFamily, ThemeScope, Typeface};
use renderer::{Chart, Color, ExportOptions, ExportSource, Renderer, SeriesConfig};

const FAMILIES: [&str; 3] = [
    Typeface::DASHBOARD_SANS,
    Typeface::DASHBOARD_SANS_MEDIUM,
    Typeface::DASHBOARD_SANS_SEMIBOLD,
];

/// Registers the columns of [`titled_chart`]'s series with `renderer`.
fn register_columns(renderer: &mut Renderer) {
    let xs: Vec<f64> = (0..48).map(f64::from).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| 1200.0 + 300.0 * (x / 6.0).sin())
        .collect();
    let flat: Vec<f64> = xs.iter().map(|x| 900.0 + 8.0 * x).collect();
    renderer.add_column("t", &xs).unwrap();
    renderer.add_column("load", &ys).unwrap();
    renderer.add_column("base", &flat).unwrap();
}

/// A titled line chart with axis titles and a legend over the columns
/// [`register_columns`] registers.
fn titled_chart() -> (Chart, Vec<SeriesConfig>) {
    let series = vec![
        SeriesConfig::line("load", "t", "load").label("Load"),
        SeriesConfig::line("base", "t", "base").label("Baseline"),
    ];
    let mut chart = Chart::sized(640, 360);
    let config = chart.config_mut();
    config.chart_title.text = RichText::plain("Requests per minute", Color::BLACK, 24.0, "");
    config.bottom_x.title_option.text = RichText::plain("Minute", Color::BLACK, 18.0, "");
    config.left_y.title_option.text = RichText::plain("Requests", Color::BLACK, 18.0, "");
    config.legend.visible = true;
    (chart, series)
}

/// The two dashboard families (#530).
const DASHBOARDS: [ThemeFamily; 2] = [ThemeFamily::Dashboard, ThemeFamily::DashboardDark];

/// The chart with the dashboard `family` applied, and with its line member
/// applied with the typeface taken out.
fn themed(family: ThemeFamily) -> [(Chart, Vec<SeriesConfig>); 2] {
    let (mut dashboard, mut series) = titled_chart();
    dashboard.apply_theme(family.name(), &mut series).unwrap();
    let (mut plain, mut plain_series) = titled_chart();
    let mut theme = family.theme(ChartKind::Line);
    theme.chrome = theme.chrome.with_typeface(None);
    plain
        .apply_custom_theme_to(&theme, &mut plain_series, ThemeScope::All)
        .unwrap();
    [(dashboard, series), (plain, plain_series)]
}

/// A chart in either dashboard family exports as PNG at 1x and 2x, with
/// the feature and without it. With it the texts draw in Figgy Dashboard
/// Sans, so the image differs from the chart without the typeface; without
/// it the families fall back to the default face and the images are the
/// same.
#[test]
fn a_dashboard_chart_exports_at_1x_and_2x() {
    let mut renderer = headless_renderer();
    register_columns(&mut renderer);
    for family in DASHBOARDS {
        exports_at_1x_and_2x(&mut renderer, family);
    }
}

/// [`a_dashboard_chart_exports_at_1x_and_2x`] for `family`.
fn exports_at_1x_and_2x(renderer: &mut Renderer, family: ThemeFamily) {
    let [(dashboard, series), (plain, plain_series)] = themed(family);
    assert_eq!(
        dashboard.config().chart_title.text.font,
        Typeface::DASHBOARD_SANS_SEMIBOLD
    );
    assert_eq!(plain.config().chart_title.text.font, "");
    for scale in [1.0, 2.0] {
        let options = ExportOptions::document(scale);
        let png = renderer
            .export_png_blocking(ExportSource::chart(&dashboard, &series), options)
            .unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{family} {scale}x");
        let drawn = renderer
            .export_rgba_blocking(ExportSource::chart(&dashboard, &series), options)
            .unwrap();
        assert_eq!(
            (drawn.width, drawn.height),
            ((640.0 * scale) as u32, (360.0 * scale) as u32),
            "{family} {scale}x"
        );
        let fallback = renderer
            .export_rgba_blocking(ExportSource::chart(&plain, &plain_series), options)
            .unwrap();
        if cfg!(feature = "font-dashboard") {
            assert!(
                drawn.rgba != fallback.rgba,
                "{family} {scale}x: the dashboard faces draw the texts"
            );
        } else {
            assert!(
                drawn.rgba == fallback.rgba,
                "{family} {scale}x: the family names fall back to the default face"
            );
        }
    }
}

/// The family names are available with the feature and fall back without
/// it, like any unknown family.
#[test]
fn the_family_names_resolve_only_with_the_feature() {
    for family in FAMILIES {
        assert_eq!(
            font_family_available(family),
            cfg!(feature = "font-dashboard"),
            "{family}"
        );
    }
    assert!(!font_family_available("Figgy Dashboard Sans Light"));
}

/// The width of `text` in `family` at 100 px, set in bold when `bold`.
#[cfg(feature = "font-dashboard")]
fn width(text: &str, family: &str, bold: bool) -> f32 {
    let mut rich = RichText::plain(text, Color::BLACK, 100.0, family);
    for segment in &mut rich.segments {
        segment.bold = bold;
    }
    renderer::text_render::measure_rich_text(&rich, renderer::text_render::FontPolicy::Standard)
        .width
}

/// With the feature, the four weights resolve by their family names: a
/// title in each draws its own face, and none draws the default face. The
/// Bold face is the Regular family's bold segment. (The weights share their
/// advances, so their texts measure alike and only their ink differs.)
#[cfg(feature = "font-dashboard")]
#[test]
fn the_four_weights_resolve_by_family_name() {
    let mut renderer = headless_renderer();
    let weights = [
        (Typeface::DASHBOARD_SANS, false),
        (Typeface::DASHBOARD_SANS_MEDIUM, false),
        (Typeface::DASHBOARD_SANS_SEMIBOLD, false),
        (Typeface::DASHBOARD_SANS, true),
        ("", false),
    ];
    let images: Vec<Vec<u8>> = weights
        .iter()
        .map(|&(family, bold)| {
            let mut chart = Chart::sized(480, 200);
            let mut title = RichText::plain("Revenue 1,284.50", Color::BLACK, 32.0, family);
            for segment in &mut title.segments {
                segment.bold = bold;
            }
            chart.config_mut().chart_title.text = title;
            renderer
                .export_rgba_blocking(
                    ExportSource::chart(&chart, &[]),
                    ExportOptions::document(1.0),
                )
                .unwrap()
                .rgba
        })
        .collect();
    for (i, a) in images.iter().enumerate() {
        for (j, b) in images.iter().enumerate().skip(i + 1) {
            assert!(a != b, "{:?} and {:?} draw alike", weights[i], weights[j]);
        }
    }
}

/// With the feature, the figures are tabular in every weight: each digit,
/// `+` and the minus sign advance 620/1000 em, so tick labels line up.
#[cfg(feature = "font-dashboard")]
#[test]
fn every_figure_shares_one_advance() {
    for family in FAMILIES {
        for bold in [false, true] {
            for figure in "0123456789+\u{2212}".chars() {
                let advance = width(&figure.to_string(), family, bold);
                assert!(
                    (advance - 62.0).abs() < 1e-3,
                    "{family} bold={bold} {figure:?}: {advance}"
                );
            }
            // A tick label's width is the sum of its glyphs' advances.
            assert!(
                (width("1111", family, bold) - width("8888", family, bold)).abs() < 1e-3,
                "{family} bold={bold}"
            );
        }
    }
}

/// The dashboard families' radial members name the faces too.
#[test]
fn the_dashboard_radial_member_names_the_faces() {
    for family in DASHBOARDS {
        let theme = family.radial();
        assert_eq!(theme.typeface, Some(Typeface::dashboard_sans()), "{family}");
        let mut chart = renderer::RadialChart::default().with_title("Share");
        chart.apply_theme(family.name()).unwrap();
        assert_eq!(chart.font_family, Typeface::DASHBOARD_SANS, "{family}");
        assert_eq!(
            chart.chart_title.as_ref().unwrap().text.font,
            Typeface::DASHBOARD_SANS_SEMIBOLD,
            "{family}"
        );
    }
}

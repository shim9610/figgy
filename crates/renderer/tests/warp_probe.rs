//! Throwaway WARP probe (never merged): draws the milkyway look on a few
//! scenes and prints how many data-area pixels the series change.
#![cfg(not(target_arch = "wasm32"))]

#[path = "support/harness.rs"]
mod harness;
#[path = "support/gpu.rs"]
mod test_gpu;
use harness::headless_renderer as renderer;
#[path = "support/playground_scenes.rs"]
mod scenes;
#[path = "../examples/support/looks.rs"]
mod looks;

use renderer::config::{AxisScale, DrawStyle};
use renderer::theme::{Theme, ThemeScope};
use renderer::{Chart, Config, ExportOptions, RasterImage, Renderer, SeriesConfig};
use scenes::SceneKind;

const CHANGED: u8 = 24;

fn export(r: &mut Renderer, chart: &Chart, series: &[SeriesConfig]) -> RasterImage {
    scenes::export_scene(r, chart, series, &[], |r, source| {
        r.export_rgba_blocking(source, ExportOptions::document(1.0))
    })
    .unwrap()
}

fn changed(config: &Config, a: &RasterImage, b: &RasterImage) -> usize {
    let areas = std::iter::once(config)
        .chain(config.subplots.iter().map(|s| &s.config))
        .map(|c| c.data_area().unwrap().0);
    let mut n = 0;
    for area in areas {
        for y in area.y..(area.y + area.height).min(a.height) {
            for x in area.x..(area.x + area.width).min(a.width) {
                let at = ((y * a.width + x) * 4) as usize;
                if (0..4).any(|i| a.rgba[at + i].abs_diff(b.rgba[at + i]) > CHANGED) {
                    n += 1;
                }
            }
        }
    }
    n
}

fn variant(name: &str) -> Theme {
    let mut theme = looks::milkyway();
    if let DrawStyle::Milkyway(o) = &mut theme.chrome.draw_style {
        match name {
            "ribbon-only" => {
                o.star_density = 0.0;
                o.ribbon_intensity = 1.0;
            }
            "stars-only" => o.ribbon_intensity = 0.0,
            _ => {}
        }
    }
    theme
}

fn linearize(config: &mut Config) {
    for c in std::iter::once(&mut *config) {
        for axis in [&mut c.bottom_x, &mut c.top_x, &mut c.left_y, &mut c.right_y] {
            axis.scale = AxisScale::Linear;
        }
    }
}

#[test]
fn probe() {
    let mut r = renderer();
    let dir = std::env::var("PROBE_OUT").unwrap_or_else(|_| "probe-out".into());
    let tag = std::env::var("PROBE_TAG").unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let cases: &[(SceneKind, bool)] = &[
        (SceneKind::Lines, false),
        (SceneKind::LogAxes, false),
        (SceneKind::LogAxes, true),
        (SceneKind::BrokenAxes, false),
    ];
    for &(kind, linear) in cases {
        let scene = scenes::build(&mut r, kind, 1_000).unwrap();
        let mut config = scene.config.clone();
        if linear {
            linearize(&mut config);
        }
        for v in ["full", "ribbon-only", "stars-only"] {
            let theme = variant(v);
            let mut chart = Chart::new(config.clone());
            let mut series = scene.series.clone();
            chart
                .apply_custom_theme_to(&theme, &mut series, ThemeScope::All)
                .unwrap();
            let drawn = export(&mut r, &chart, &series);
            let chrome = export(&mut r, &chart, &[]);
            let n = changed(chart.config(), &drawn, &chrome);
            let name = format!("{kind:?}{}-{v}", if linear { "-linear" } else { "" });
            eprintln!("PROBE {tag} {name}: {n} changed pixels");
            std::fs::write(
                format!("{dir}/{tag}-{name}.png"),
                renderer::encode_png(&drawn).unwrap(),
            )
            .unwrap();
        }
    }
}

//! Text without a bundled face (#525). With every bundled font feature off
//! (`--no-default-features --features helpers,test-internals`), text that no face can
//! draw fails with `FiggyError::NoFont` instead of drawing `.notdef` boxes, a
//! registered font makes text work again, a math formula needs a face with a
//! MATH table, and a sketch chart without the handwritten face draws with the
//! standard chain.
//!
//! `ci/verify.py static` runs it. It draws on the CPU only (the decoration
//! raster), so it needs no GPU. With any bundled font feature on (the default
//! test run) it compiles to nothing.
//!
//! Font registration is process-wide, so the whole sequence is one test.
#![cfg(not(any(
    feature = "font-sans",
    feature = "font-math",
    feature = "font-handwritten"
)))]

use renderer::axis_render::{AxisLayerKind, try_raster_chart_layer_to_rgba_with_selection_at};
use renderer::config::{DrawStyle, SketchOptions, TickVisibility};
use renderer::layout::{ChartArea, Rect};
use renderer::text::RichText;
use renderer::text_render::{FontPolicy, font_family_available, measure_rich_text};
use renderer::{Color, Config, FiggyError, FontRole};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;

/// A chart whose only text is its title: no axis chrome, labels, axis titles
/// or grid.
fn title_config(title: RichText) -> Config {
    let mut cfg = renderer::default::default_config();
    cfg.chart_area = ChartArea(Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    });
    for axis in [
        &mut cfg.top_x,
        &mut cfg.bottom_x,
        &mut cfg.left_y,
        &mut cfg.right_y,
    ] {
        axis.line_visible = false;
        axis.tick = TickVisibility::None;
        axis.label_style.visible = false;
        axis.label_style.label_visible = false;
        axis.title_option.visible = false;
    }
    cfg.grid.show_major_x = false;
    cfg.grid.show_major_y = false;
    cfg.grid.show_minor_x = false;
    cfg.grid.show_minor_y = false;
    cfg.chart_title.text = title;
    cfg
}

fn sketch(mut cfg: Config) -> Config {
    cfg.draw_style = DrawStyle::Sketch(SketchOptions::default());
    cfg
}

fn raster(cfg: &Config, scale: f32) -> renderer::Result<Vec<u8>> {
    try_raster_chart_layer_to_rgba_with_selection_at(cfg, AxisLayerKind::All, &[], scale)
}

fn has_ink(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4).any(|p| p[3] > 0)
}

fn no_font(result: renderer::Result<Vec<u8>>) -> Option<FontRole> {
    match result {
        Err(FiggyError::NoFont { role }) => Some(role),
        other => panic!("expected NoFont, got {:?}", other.map(|rgba| rgba.len())),
    }
}

/// Point fontconfig at a configuration whose only font directory is empty,
/// so the native system font scan finds nothing. Linux reads the system
/// fonts through fontconfig; elsewhere the scan may still find fonts.
fn hide_system_fonts() {
    let dir = std::env::temp_dir().join(format!("figgy-no-fonts-{}", std::process::id()));
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let conf = dir.join("fonts.conf");
    std::fs::write(
        &conf,
        format!(
            "<?xml version=\"1.0\"?>\n<fontconfig><dir>{}</dir></fontconfig>\n",
            fonts.display()
        ),
    )
    .unwrap();
    // SAFETY: this binary has one test, and this runs first, before any
    // other thread exists or the font scan reads the environment.
    unsafe { std::env::set_var("FONTCONFIG_FILE", &conf) };
}

#[test]
fn text_without_a_face_is_an_error_until_a_font_is_registered() {
    hide_system_fonts();
    let plain = title_config(RichText::plain("Growth", Color::BLACK, 20.0, ""));
    let math = title_config(RichText::from_label("$x^2$", Color::BLACK, 20.0, ""));

    if font_family_available("") {
        // A system font resolved (not Linux): the error cannot be provoked
        // here, but text still draws.
        assert!(
            cfg!(not(target_os = "linux")),
            "the system scan was not emptied"
        );
        eprintln!("system fonts found; skipping the no-face checks");
    } else {
        // No bundled face, no registered font, no system font: every text
        // draw fails with the role it asked for, at 1x and 2x.
        for scale in [1.0, 2.0] {
            assert_eq!(no_font(raster(&plain, scale)), Some(FontRole::Sans));
            assert_eq!(
                no_font(raster(&sketch(plain.clone()), scale)),
                Some(FontRole::Handwritten)
            );
            assert_eq!(no_font(raster(&math, scale)), Some(FontRole::Math));
        }
        // Measurement lays the text out empty; it never fails.
        let m = measure_rich_text(&plain.chart_title.text, FontPolicy::Standard);
        assert_eq!(m.width, 0.0);
        // A chart without text still draws.
        let empty = title_config(RichText::plain("", Color::BLACK, 20.0, ""));
        assert!(raster(&empty, 1.0).is_ok());
    }

    // A registered font draws the text, the default family included.
    let families = renderer::register_font_bytes(
        include_bytes!("../fonts/LiberationSans-Regular.ttf").to_vec(),
    )
    .unwrap();
    assert_eq!(families, ["Liberation Sans"]);
    assert!(font_family_available(""));
    for scale in [1.0, 2.0] {
        let drawn = raster(&plain, scale).expect("a registered font draws");
        assert!(has_ink(&drawn));
        // Without the handwritten face, a sketch chart draws its text with
        // the standard chain, which is not an error.
        let sketched = raster(&sketch(plain.clone()), scale).expect("sketch falls back");
        assert!(has_ink(&sketched));
    }
    assert!(measure_rich_text(&plain.chart_title.text, FontPolicy::Standard).width > 0.0);
    assert!(
        measure_rich_text(&plain.chart_title.text, FontPolicy::Handwritten).width > 0.0,
        "sketch measures with the standard chain"
    );

    // A face without a MATH table cannot lay out a formula.
    for scale in [1.0, 2.0] {
        assert_eq!(no_font(raster(&math, scale)), Some(FontRole::Math));
    }
    // A registered math face can, whatever family the text names.
    renderer::register_font_bytes(include_bytes!("../fonts/NewCMMath-Regular.otf").to_vec())
        .unwrap();
    for scale in [1.0, 2.0] {
        assert!(has_ink(
            &raster(&math, scale).expect("a registered math face")
        ));
    }
}

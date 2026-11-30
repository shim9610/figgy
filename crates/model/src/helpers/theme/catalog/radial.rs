//! Radial (pie, donut, sunburst) themes.

use super::super::{RadialTheme, ThemeFamily, Typeface};
use super::{COOL_BG, COOL_INK, DASH_INK, DASH_PAGE, DASH_PALETTE, rgb};
use crate::material::Material;

/// `family`'s radial member: the gallery's ceramic chart, a flat dashboard
/// donut for cool slate, the night portfolio, the pop-art pie on cream and
/// the flat operations donut of the dashboard.
pub(super) fn member(family: ThemeFamily) -> RadialTheme {
    match family {
        ThemeFamily::Gallery => ceramic(),
        ThemeFamily::CoolSlate => cool_slate(),
        ThemeFamily::Midnight => portfolio(),
        ThemeFamily::WarmPaper => pop_art(),
        ThemeFamily::Dashboard => dashboard(),
    }
}

/// The gallery's raised chart: glazed ceramic slices in blue, lime, slate,
/// orange and cyan, seen from an oblique camera with rounded corners, a
/// narrow gap and a soft shadow on white; the nodes below the top level
/// take their branch's colour, paler at each ring.
fn ceramic() -> RadialTheme {
    let mut theme = RadialTheme::documented();
    theme.palette = vec![
        rgb(51, 132, 245),
        rgb(165, 216, 72),
        rgb(80, 96, 121),
        rgb(255, 151, 62),
        rgb(48, 192, 230),
    ];
    theme.material = Material::Ceramic;
    theme.tilt_degrees = 55.0;
    theme.depth = 0.16;
    theme.bevel = 0.025;
    theme.gap_degrees = 1.4;
    theme.inner_corner = 0.045;
    theme.outer_corner = 0.045;
    theme.roughness = 0.3;
    theme.texture_strength = 0.12;
    theme.shadow = true;
    // A sunburst's rings and a split's detail follow their branch's colour,
    // each ring paler (#357).
    theme.child_tint = Some(0.22);
    theme
}

/// The pop-art pie: toon slices in coral, periwinkle, yellow and mint with
/// a bold ink rim and separators, tilted on cream, large text.
fn pop_art() -> RadialTheme {
    let ink = rgb(49, 43, 59);
    let mut theme = RadialTheme::documented();
    theme.palette = vec![
        rgb(245, 103, 87),
        rgb(111, 126, 241),
        rgb(247, 191, 65),
        rgb(95, 196, 170),
    ];
    theme.background = rgb(255, 248, 237);
    theme.label_color = ink;
    theme.font_size = 23.0;
    theme.title_size = 34.5;
    theme.material = Material::Toon;
    theme.tilt_degrees = 45.0;
    theme.depth = 0.14;
    theme.bevel = 0.0;
    theme.gap_degrees = 2.0;
    theme.inner_corner = 0.0;
    theme.outer_corner = 0.02;
    theme.texture_strength = 0.0;
    theme.shadow = false;
    theme.outline.rim = true;
    theme.outline.separators = true;
    theme.outline.width = 2.0;
    theme.outline.color = ink;
    theme
}

/// The night portfolio: pearl slices in periwinkle, mint, rose and sand,
/// deep and rounded under an oblique camera, with a shadow on midnight and
/// pale text.
fn portfolio() -> RadialTheme {
    let mut theme = RadialTheme::documented();
    theme.palette = vec![
        rgb(145, 159, 244),
        rgb(99, 204, 192),
        rgb(236, 166, 187),
        rgb(218, 200, 146),
    ];
    theme.background = rgb(19, 22, 39);
    theme.label_color = rgb(218, 224, 241);
    theme.font_size = 23.0;
    theme.title_size = 34.5;
    theme.material = Material::Pearl;
    theme.gloss = 0.65;
    theme.roughness = 0.3;
    theme.texture_strength = 0.45;
    theme.texture_scale = 1.0;
    theme.tilt_degrees = 55.0;
    theme.depth = 0.19;
    theme.bevel = 0.025;
    theme.gap_degrees = 2.0;
    theme.inner_corner = 0.06;
    theme.outer_corner = 0.045;
    theme.shadow = true;
    theme
}

/// The dashboard chart: satin teal, coral, violet, amber and blue slices,
/// flat and seen from above with a narrow gap and soft corners, slate text
/// on a cool off-white.
fn cool_slate() -> RadialTheme {
    let mut theme = RadialTheme::documented();
    theme.palette = vec![
        rgb(37, 150, 160),
        rgb(232, 104, 84),
        rgb(112, 92, 212),
        rgb(228, 170, 50),
        rgb(70, 130, 206),
    ];
    theme.background = COOL_BG;
    theme.label_color = COOL_INK;
    theme.font_size = 20.0;
    theme.title_size = 30.0;
    theme.material = Material::Matte;
    theme.gloss = 0.2;
    theme.texture_strength = 0.0;
    theme.gap_degrees = 1.2;
    theme.inner_corner = 0.02;
    theme.outer_corner = 0.02;
    theme.child_tint = Some(0.22);
    theme
}

/// The operations donut (#527): flat matte slices in the dashboard's blue,
/// teal, amber, violet and sky seen from above with a narrow gap, navy
/// labels in Figgy Dashboard Sans on the cool grey page.
fn dashboard() -> RadialTheme {
    let mut theme = RadialTheme::documented();
    theme.palette = DASH_PALETTE[..5].to_vec();
    theme.background = DASH_PAGE;
    theme.label_color = DASH_INK;
    theme.font_size = 18.0;
    theme.title_size = 28.0;
    theme.typeface = Some(Typeface::dashboard_sans());
    theme.material = Material::Matte;
    theme.gloss = 0.0;
    theme.texture_strength = 0.0;
    theme.gap_degrees = 1.0;
    theme.inner_corner = 0.01;
    theme.outer_corner = 0.01;
    theme.child_tint = Some(0.22);
    theme
}

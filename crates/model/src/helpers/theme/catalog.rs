//! The families' members (#295): a theme for every chart kind in each
//! family's chrome and colours ([`member`], [`radial_member`]).
//!
//! Bases carry the chrome several members share, and each member adds its
//! palette and its series family's part:
//! - [`gallery`]: white paper, a navy title, a slate frame and a pale grid;
//! - [`scene`]: the designed scenes' chrome, an opaque background with no
//!   axis lines or ticks, a horizontal grid and large text;
//! - [`document`]: a transparent background, an open frame without ticks in
//!   the text colour and a pale value grid;
//! - [`cool_slate`], [`midnight`] and [`warm_paper`]: the scene chrome in
//!   the colours of those families;
//! - [`dashboard`]: the scene chrome on a cool grey page with white panels,
//!   its texts in Figgy Dashboard Sans (#527).

use super::{ChartKind, ChromeTheme, RadialTheme, Theme, ThemeFamily, Typeface};
use crate::color::Color;
use crate::colormap::ColorMap;
use crate::line::LineStylePreset;
use crate::preset::{AxisPreset, ColorCycle};

mod bars;
mod fields;
mod radial;
mod science;
mod xy;

/// `family`'s member for `kind`, its palettes filled to
/// [`MIN_PALETTE`] colours ([`filled`]).
pub(super) fn member(family: ThemeFamily, kind: ChartKind) -> Theme {
    let mut theme = designed_member(family, kind);
    let paper = paper(&theme.chrome);
    let series = &mut theme.series;
    series.palette = filled(&series.palette, family, paper);
    series.range_bars.states = filled(&series.range_bars.states, family, paper);
    series.ternary.regions = filled(&series.ternary.regions, family, paper);
    theme
}

/// The fill the series are drawn on, as the theme matrix test reads it:
/// the plot's opaque fill, otherwise the chart's, otherwise white.
fn paper(chrome: &ChromeTheme) -> Color {
    match chrome.plot_background {
        Some(fill) if fill.a == 1.0 => fill,
        _ => chrome.background.unwrap_or(Color::WHITE),
    }
}

/// `family`'s member for `kind` as designed, before [`filled`].
fn designed_member(family: ThemeFamily, kind: ChartKind) -> Theme {
    match kind {
        ChartKind::Line
        | ChartKind::Scatter
        | ChartKind::ErrorBars
        | ChartKind::Stem
        | ChartKind::Probability => xy::member(family, kind),
        ChartKind::Histogram
        | ChartKind::CategoryBars
        | ChartKind::Distribution
        | ChartKind::RangeBars => bars::member(family, kind),
        ChartKind::Field
        | ChartKind::VectorField
        | ChartKind::Surface3d
        | ChartKind::TriMesh
        | ChartKind::Polar
        | ChartKind::Radar
        | ChartKind::Parallel
        | ChartKind::Ternary => fields::member(family, kind),
        ChartKind::EnergyLevels | ChartKind::Feynman => science::member(family, kind),
    }
}

/// `family`'s radial member, its palette filled to [`MIN_PALETTE`]
/// colours ([`filled`]).
pub(super) fn radial_member(family: ThemeFamily) -> RadialTheme {
    let mut theme = radial::member(family);
    theme.palette = filled(&theme.palette, family, theme.background);
    theme
}

/// The fewest colours a member's palette holds (#357): a chart with up to
/// this many series, states or regions repeats no colour.
pub(super) const MIN_PALETTE: usize = 8;

/// How far apart, in RGB (each channel `0..=1`), a colour added by
/// [`filled`] stays from every colour already in the palette, so that no
/// added colour reads as a repeat of a designed one.
const MIN_FILL_DISTANCE: f32 = 0.25;

/// The WCAG contrast ratio an added colour reaches against the fill it is
/// drawn on, the floor every opaque palette colour of a member meets.
const MIN_FILL_CONTRAST: f32 = 1.5;

/// The presets a family's palettes are filled from, in order (#357); the
/// high-contrast set comes last, so a palette always fills.
fn fill_sources(family: ThemeFamily) -> [ColorCycle; 3] {
    let [first, second] = match family {
        ThemeFamily::Gallery => [ColorCycle::Balanced, ColorCycle::Dark2],
        ThemeFamily::CoolSlate => [ColorCycle::Tableau10, ColorCycle::Dark2],
        ThemeFamily::Midnight => [ColorCycle::Set2, ColorCycle::Plotly],
        ThemeFamily::WarmPaper => [ColorCycle::Dark2, ColorCycle::Tableau10],
        ThemeFamily::Dashboard => [ColorCycle::Tableau10, ColorCycle::Dark2],
    };
    [first, second, ColorCycle::HighContrast]
}

/// WCAG contrast ratio of two opaque colours, 1 to 21.
fn contrast(a: Color, b: Color) -> f32 {
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = |c: Color| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `palette` with colours from `family`'s fill presets ([`fill_sources`])
/// appended, in their order, until it holds [`MIN_PALETTE`] colours. The
/// designed colours keep their places, so the first series look as they
/// did; an added colour takes the first colour's opacity and is skipped
/// when it lies within [`MIN_FILL_DISTANCE`] of a colour already in or
/// falls below [`MIN_FILL_CONTRAST`] against `paper`, the fill it is drawn
/// on. An empty palette, which keeps every series colour, stays empty.
fn filled(palette: &[Color], family: ThemeFamily, paper: Color) -> Vec<Color> {
    let mut out = palette.to_vec();
    let Some(first) = palette.first() else {
        return out;
    };
    let near = |a: &Color, b: &Color| {
        let (dr, dg, db) = (a.r - b.r, a.g - b.g, a.b - b.b);
        (dr * dr + dg * dg + db * db).sqrt() < MIN_FILL_DISTANCE
    };
    for cycle in fill_sources(family) {
        for color in cycle.colors() {
            if out.len() >= MIN_PALETTE {
                return out;
            }
            if contrast(*color, paper) >= MIN_FILL_CONTRAST
                && !out.iter().any(|kept| near(kept, color))
            {
                out.push(alpha(*color, first.a));
            }
        }
    }
    out
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

/// `color` at opacity `a`.
const fn alpha(color: Color, a: f32) -> Color {
    Color::new(color.r, color.g, color.b, a)
}

/// The gallery's white-paper chrome: the documented look with a navy
/// title, a slate frame, a pale major grid and smaller text. Tick labels and
/// the legend keep the documented black.
fn gallery(kind: ChartKind) -> Theme {
    let mut theme = Theme::documented(kind);
    let chrome = &mut theme.chrome;
    chrome.ink = rgb(24, 39, 63);
    chrome.frame_ink = rgb(88, 102, 123);
    chrome.title_size = 26.0;
    chrome.axis_title_size = 18.0;
    chrome.tick_label_size = 16.0;
    chrome.grid.major_x.color = rgb(230, 235, 242);
    chrome.grid.major_y.color = rgb(230, 235, 242);
    chrome.colorbar.gap = 24.0;
    theme
}

/// The designed scenes' chrome on `bg`, in `ink`, with a horizontal grid in
/// `grid`: no axis lines or ticks, large text, an opaque legend in the
/// background colour and a slim colourbar without ticks.
fn scene(kind: ChartKind, bg: Color, ink: Color, grid: Color) -> Theme {
    let mut theme = Theme::documented(kind);
    let chrome = &mut theme.chrome;
    chrome.background = Some(bg);
    chrome.axis_preset = AxisPreset::Minimal;
    chrome.ink = ink;
    chrome.frame_ink = ink;
    chrome.label_ink = ink;
    chrome.title_size = 34.0;
    chrome.axis_title_size = 23.0;
    chrome.tick_label_size = 21.0;
    chrome.legend_size = 22.0;
    chrome.grid.major_x.show = false;
    chrome.grid.major_x.color = grid;
    chrome.grid.major_y.show = true;
    chrome.grid.major_y.color = grid;
    chrome.grid.major_y.width = 1.0;
    chrome.grid.major_y.style = LineStylePreset::Solid;
    chrome.grid.minor_x.show = false;
    chrome.grid.minor_y.show = false;
    chrome.legend_fill = bg;
    chrome.legend_border = bg;
    chrome.legend_padding = 15.0;
    let bar = &mut chrome.colorbar;
    bar.border = alpha(ink, 0.25);
    bar.border_width = 1.0;
    bar.thickness = 16.0;
    bar.length = 0.6;
    bar.gap = 24.0;
    bar.ticks = crate::config::TickVisibility::None;
    bar.label_size = 18.0;
    theme
}

/// The legacy documents' chrome (`Config::from_categorical`,
/// `Config::from_boxplot`) in `text`: a transparent background, the left
/// and bottom axis lines in the text colour without ticks, every text in
/// the text colour at the gallery's sizes ([`gallery`]: a 26 px title,
/// 18 px axis titles, 16 px tick labels and the documented 14 px legend,
/// #357), and a pale horizontal grid.
fn document(kind: ChartKind, text: Color) -> Theme {
    let mut theme = Theme::documented(kind);
    let chrome = &mut theme.chrome;
    // An open frame without its ticks: lines on the labelled sides only,
    // the tick labels where the hidden ticks leave them.
    chrome.axis_preset = AxisPreset::OpenOutward;
    chrome.ticks = false;
    chrome.axis_width = 1.0;
    chrome.ink = text;
    chrome.frame_ink = text;
    chrome.label_ink = text;
    // The gallery chrome's text sizes, as every other gallery member's.
    let sizes = gallery(kind).chrome;
    chrome.title_size = sizes.title_size;
    chrome.axis_title_size = sizes.axis_title_size;
    chrome.tick_label_size = sizes.tick_label_size;
    chrome.legend_size = sizes.legend_size;
    let grid = &mut chrome.grid;
    grid.major_x.show = false;
    grid.major_x.color = rgb(224, 229, 235);
    grid.major_y.show = true;
    grid.major_y.color = rgb(224, 229, 235);
    grid.minor_x.show = false;
    grid.minor_y.show = false;
    theme
}

/// The cool-slate family's paper, ink and grid.
const COOL_BG: Color = rgb(247, 248, 253);
const COOL_INK: Color = rgb(52, 57, 85);
const COOL_GRID: Color = rgb(228, 231, 240);
/// The midnight family's screen, ink and grid.
const NIGHT_BG: Color = rgb(14, 22, 38);
const NIGHT_INK: Color = rgb(182, 199, 222);
const NIGHT_GRID: Color = rgb(36, 49, 70);
/// The warm-paper family's paper, ink and grid.
const WARM_BG: Color = rgb(252, 249, 244);
const WARM_INK: Color = rgb(70, 60, 56);
const WARM_GRID: Color = rgb(235, 228, 216);

/// The dashboard family's page, panels, ink, secondary text and hairline
/// grid, its primary blue, and the green and red of rises and falls (#527).
const DASH_PAGE: Color = rgb(238, 242, 246);
const DASH_PANEL: Color = Color::WHITE;
const DASH_INK: Color = rgb(27, 36, 48);
const DASH_MUTED: Color = rgb(91, 102, 118);
const DASH_GRID: Color = rgb(226, 231, 238);
const DASH_BLUE: Color = rgb(31, 78, 154);
const DASH_GREEN: Color = rgb(26, 127, 90);
const DASH_RED: Color = rgb(192, 57, 43);

/// The gallery family's ink: the gallery's navy title.
const GALLERY_INK: Color = rgb(24, 39, 63);

/// The families' series colours, in cycle order.
const GALLERY_PALETTE: [Color; 6] = [
    rgb(34, 104, 198),
    rgb(225, 81, 79),
    rgb(224, 123, 38),
    rgb(19, 154, 139),
    rgb(126, 87, 194),
    rgb(98, 112, 134),
];
const COOL_PALETTE: [Color; 6] = [
    rgb(37, 150, 160),
    rgb(232, 104, 84),
    rgb(112, 92, 212),
    rgb(228, 170, 50),
    rgb(70, 130, 206),
    rgb(150, 156, 174),
];
const NIGHT_PALETTE: [Color; 6] = [
    rgb(65, 227, 194),
    rgb(139, 154, 255),
    rgb(242, 186, 78),
    rgb(240, 128, 150),
    rgb(96, 208, 232),
    rgb(196, 160, 250),
];
/// One strong blue first, then colours that stay apart from it and from
/// the green and red the dashboard keeps for rises and falls.
const DASH_PALETTE: [Color; 6] = [
    DASH_BLUE,
    rgb(0, 137, 138),
    rgb(222, 145, 32),
    rgb(118, 86, 186),
    rgb(79, 148, 214),
    rgb(120, 132, 150),
];
const WARM_PALETTE: [Color; 6] = [
    rgb(204, 88, 64),
    rgb(45, 140, 135),
    rgb(118, 92, 196),
    rgb(212, 150, 48),
    rgb(70, 128, 70),
    rgb(160, 110, 90),
];

/// `family`'s series colours.
fn palette(family: ThemeFamily) -> Vec<Color> {
    match family {
        ThemeFamily::Gallery => GALLERY_PALETTE,
        ThemeFamily::CoolSlate => COOL_PALETTE,
        ThemeFamily::Midnight => NIGHT_PALETTE,
        ThemeFamily::WarmPaper => WARM_PALETTE,
        ThemeFamily::Dashboard => DASH_PALETTE,
    }
    .to_vec()
}

/// A colour map through `stops`.
fn ramp<const N: usize>(stops: [Color; N]) -> ColorMap {
    ColorMap::Custom {
        stops: stops.to_vec(),
    }
}

/// `family`'s colour map. Each ramp runs from the end that sits quietly
/// on the family's paper to the end that stands out, and the midnight ramp
/// starts at a blue that still stands off its screen.
fn colormap(family: ThemeFamily) -> ColorMap {
    match family {
        ThemeFamily::Gallery => ColorMap::Viridis,
        ThemeFamily::CoolSlate => ramp([
            rgb(237, 248, 217),
            rgb(199, 233, 180),
            rgb(127, 205, 187),
            rgb(65, 182, 196),
            rgb(29, 145, 192),
            rgb(34, 94, 168),
            rgb(12, 44, 132),
        ]),
        ThemeFamily::Midnight => ramp([
            rgb(52, 78, 170),
            rgb(50, 112, 186),
            rgb(38, 168, 180),
            rgb(110, 210, 150),
            rgb(246, 226, 110),
        ]),
        ThemeFamily::WarmPaper => ramp([
            rgb(250, 236, 204),
            rgb(242, 196, 128),
            rgb(220, 132, 76),
            rgb(170, 70, 58),
            rgb(96, 40, 56),
        ]),
        ThemeFamily::Dashboard => ramp([
            rgb(236, 242, 250),
            rgb(192, 213, 238),
            rgb(128, 170, 220),
            rgb(66, 121, 190),
            DASH_BLUE,
            rgb(16, 40, 90),
        ]),
    }
}

/// `family`'s colour map for marks: markers, arrows, rows and surfaces
/// coloured by value. Unlike a field's map, every stop stands off the
/// family's paper.
fn mark_colormap(family: ThemeFamily) -> ColorMap {
    match family {
        ThemeFamily::CoolSlate => ramp([
            rgb(244, 190, 72),
            rgb(238, 110, 92),
            rgb(170, 70, 160),
            rgb(70, 60, 160),
            rgb(24, 32, 96),
        ]),
        ThemeFamily::WarmPaper => ramp([
            rgb(230, 170, 70),
            rgb(214, 110, 64),
            rgb(170, 60, 70),
            rgb(100, 50, 110),
            rgb(45, 40, 90),
        ]),
        ThemeFamily::Dashboard => ramp([
            rgb(120, 170, 225),
            rgb(60, 120, 196),
            DASH_BLUE,
            rgb(22, 48, 104),
            rgb(14, 26, 58),
        ]),
        ThemeFamily::Gallery | ThemeFamily::Midnight => colormap(family),
    }
}

/// `family`'s chrome for `kind`, the base of the members designed for the
/// family, with the family's mark map on its colourbar. The scene families
/// write contour labels in their ink.
fn family_chrome(family: ThemeFamily, kind: ChartKind) -> Theme {
    let mut theme = match family {
        ThemeFamily::Gallery => gallery(kind),
        ThemeFamily::CoolSlate => cool_slate(kind),
        ThemeFamily::Midnight => midnight(kind),
        ThemeFamily::WarmPaper => warm_paper(kind),
        ThemeFamily::Dashboard => dashboard(kind),
    };
    theme.series.fields.colormap = mark_colormap(family);
    theme
}

/// The scene chrome ([`scene`]) with contour labels in its ink.
fn inked_scene(kind: ChartKind, bg: Color, ink: Color, grid: Color) -> Theme {
    let mut theme = scene(kind, bg, ink, grid);
    theme.series.fields.contour_label_color = ink;
    theme
}

/// The light dashboard: slate ink on a cool off-white.
fn cool_slate(kind: ChartKind) -> Theme {
    inked_scene(kind, COOL_BG, COOL_INK, COOL_GRID)
}

/// The dark screen: pale ink on midnight navy; cells a map cannot place
/// stay unpainted.
fn midnight(kind: ChartKind) -> Theme {
    let mut theme = inked_scene(kind, NIGHT_BG, NIGHT_INK, NIGHT_GRID);
    theme.series.fields.nan_color = Color::new(0.0, 0.0, 0.0, 0.0);
    theme
}

/// Warm cream paper and brown ink.
fn warm_paper(kind: ChartKind) -> Theme {
    inked_scene(kind, WARM_BG, WARM_INK, WARM_GRID)
}

/// The operations dashboard (#527): the scene chrome on a cool grey page
/// with a white panel under the data and a white legend card, navy titles,
/// slate tick labels, a hairline grid, compact text in Figgy Dashboard
/// Sans and contour labels in its ink.
fn dashboard(kind: ChartKind) -> Theme {
    let mut theme = inked_scene(kind, DASH_PAGE, DASH_INK, DASH_GRID);
    let chrome = &mut theme.chrome;
    chrome.plot_background = Some(DASH_PANEL);
    chrome.label_ink = DASH_MUTED;
    chrome.frame_ink = rgb(160, 170, 184);
    chrome.legend_ink = Some(DASH_INK);
    chrome.typeface = Some(Typeface::dashboard_sans());
    chrome.title_size = 28.0;
    chrome.axis_title_size = 18.0;
    chrome.tick_label_size = 16.0;
    chrome.legend_size = 17.0;
    chrome.legend_fill = DASH_PANEL;
    chrome.legend_border = rgb(214, 221, 230);
    chrome.legend_padding = 12.0;
    chrome.colorbar.label_size = 15.0;
    theme
}

/// A theme whose field covers the plot: no grid over it.
fn covered(mut theme: Theme) -> Theme {
    theme.chrome.grid.major_x.show = false;
    theme.chrome.grid.major_y.show = false;
    theme
}

/// A theme whose grid runs both ways: a box floor, a disc's spokes and
/// rings, a triangle's three families of lines.
fn gridded(mut theme: Theme) -> Theme {
    theme.chrome.grid.major_x.show = true;
    theme.chrome.grid.major_y.show = true;
    theme
}

/// A theme without any grid line.
fn gridless(mut theme: Theme) -> Theme {
    let grid = &mut theme.chrome.grid;
    for line in [
        &mut grid.major_x,
        &mut grid.major_y,
        &mut grid.minor_x,
        &mut grid.minor_y,
    ] {
        line.show = false;
    }
    theme
}

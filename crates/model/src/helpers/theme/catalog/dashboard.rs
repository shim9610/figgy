//! The dashboard looks derived from one page colour (#530).
//!
//! [`Dash::on`] is the one owner of the derivation: every colour of a
//! dashboard member (the panel under the data, the ink, the secondary text,
//! the grid, the series palette and the rise and fall colours) follows from
//! the page background. The light and dark dashboard families and
//! [`crate::helpers::theme::Theme::dashboard_on`] all call it. These are
//! display parameters chosen from the theme's configuration (rule 1).
//!
//! The colour maths is small and pure: WCAG relative luminance and
//! contrast, and the OKLab / OKLCH space for perceptual mixing and for
//! moving a hue's lightness until it reaches its contrast floor. Every
//! derived colour is rounded to 8 bits, so the floors hold for the colour
//! as stored.

use super::contrast;
use crate::color::Color;

/// The contrast every text ink (the ink and the secondary text) reaches
/// against the page and the panel: WCAG AA. The secondary text is held to
/// it too, as the theme matrix holds every `label_ink`, although the plan
/// asks at least [`MIN_SECONDARY_CONTRAST`].
pub(in crate::helpers::theme) const MIN_TEXT_CONTRAST: f32 = 4.5;
/// The plan's floor for the secondary text and tick labels.
#[cfg(test)]
pub(in crate::helpers::theme) const MIN_SECONDARY_CONTRAST: f32 = 3.0;
/// The contrast every series colour reaches against the panel.
pub(in crate::helpers::theme) const MIN_SERIES_CONTRAST: f32 = 3.0;
/// The margin the derivation keeps above each floor, so 8-bit rounding
/// never lands a colour below it.
const MARGIN: f32 = 0.05;
/// How much lighter, in OKLab lightness, a dark page's panel is: one step.
const PANEL_STEP: f32 = 0.035;
/// The lightness a panel on a near-black page takes at least, so the panel
/// stays visible as a step on pure black.
const MIN_DARK_PANEL_L: f32 = 0.16;
/// The share of ink in the grid, mixed into the panel.
const GRID_INK: f32 = 0.10;
/// The share of ink in the axis frame and connectors, mixed into the panel.
const FRAME_INK: f32 = 0.30;
/// The share of ink in the legend card's border, mixed into the panel.
const BORDER_INK: f32 = 0.12;
/// How far the secondary text moves from the ink toward the page at most.
const MAX_SECONDARY_MIX: f32 = 0.6;
/// The lightness step of every search.
const STEP: f32 = 0.01;

/// The series hues, in palette order: OKLCH hue in degrees and chroma.
/// Blue leads; yellow comes last, as on a light panel it darkens to a
/// mustard to reach its contrast floor. Green and red are the rise and fall
/// colours.
const HUES: [(f32, f32); 8] = [
    // blue
    (255.0, 0.16),
    // green
    (145.0, 0.17),
    // orange
    (55.0, 0.17),
    // purple
    (305.0, 0.16),
    // red
    (20.0, 0.19),
    // teal
    (195.0, 0.12),
    // pink
    (340.0, 0.16),
    // yellow
    (95.0, 0.16),
];
/// The lightness each hue starts its search from: a vivid tone on a dark
/// panel, a deeper one on a light panel.
const DARK_START_L: f32 = 0.74;
const LIGHT_START_L: f32 = 0.62;
/// The ink's starting lightness on a dark and on a light page.
const DARK_INK_L: f32 = 0.90;
const LIGHT_INK_L: f32 = 0.25;
/// The most chroma the ink takes from the page's hue.
const INK_CHROMA: f32 = 0.02;

/// Every colour of a dashboard look, derived from its page by [`Self::on`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::helpers::theme) struct Dash {
    /// Whether the page is dark: light ink on it.
    pub dark: bool,
    /// The page: the chart area's fill.
    pub page: Color,
    /// The panel under the data: one step lighter than a dark page, white
    /// on a light page.
    pub panel: Color,
    /// Titles, the legend and other primary text.
    pub ink: Color,
    /// Secondary text and tick labels: the ink mixed toward the page.
    pub muted: Color,
    /// The faint grid: the ink mixed into the panel.
    pub grid: Color,
    /// The axis frame and connectors: a stronger mix of the ink into the
    /// panel.
    pub frame: Color,
    /// The legend card's border.
    pub border: Color,
    /// The series colours: blue, green, orange, purple, red, teal, pink
    /// and yellow, each at least [`MIN_SERIES_CONTRAST`] against the panel.
    pub palette: [Color; 8],
}

/// The palette's places.
pub(in crate::helpers::theme) const BLUE: usize = 0;
pub(in crate::helpers::theme) const GREEN: usize = 1;
pub(in crate::helpers::theme) const ORANGE: usize = 2;
pub(in crate::helpers::theme) const PURPLE: usize = 3;
pub(in crate::helpers::theme) const RED: usize = 4;
pub(in crate::helpers::theme) const TEAL: usize = 5;

impl Dash {
    /// Every colour of the dashboard look on `page`, which is taken opaque.
    pub(in crate::helpers::theme) fn on(page: Color) -> Self {
        let page = quantized(Color { a: 1.0, ..page });
        let dark = contrast(Color::WHITE, page) >= contrast(Color::BLACK, page);
        let [l, a, b] = oklab(page);
        let panel = if dark {
            from_oklab([(l + PANEL_STEP).max(MIN_DARK_PANEL_L), a, b])
        } else {
            Color::WHITE
        };
        let reaches = |color: Color, floor: f32| {
            contrast(color, page) >= floor + MARGIN && contrast(color, panel) >= floor + MARGIN
        };
        // The ink takes a trace of the page's hue.
        let (chroma, hue) = ((a * a + b * b).sqrt().min(INK_CHROMA), b.atan2(a));
        let direction = if dark { STEP } else { -STEP };
        let mut ink_l = if dark { DARK_INK_L } else { LIGHT_INK_L };
        let mut ink = oklch(ink_l, chroma, hue);
        while !reaches(ink, MIN_TEXT_CONTRAST) && (0.0..=1.0).contains(&ink_l) {
            ink_l += direction;
            ink = oklch(ink_l.clamp(0.0, 1.0), chroma, hue);
        }
        // The secondary text: as far toward the page as the floor allows.
        let mut share = MAX_SECONDARY_MIX;
        let mut muted = mix(ink, page, share);
        while !reaches(muted, MIN_TEXT_CONTRAST) && share > 0.0 {
            share = (share - 2.0 * STEP).max(0.0);
            muted = mix(ink, page, share);
        }
        let palette = HUES.map(|(hue, chroma)| {
            let hue = hue.to_radians();
            let mut l = if dark { DARK_START_L } else { LIGHT_START_L };
            let mut color = oklch(l, chroma, hue);
            while contrast(color, panel) < MIN_SERIES_CONTRAST + MARGIN && (0.0..=1.0).contains(&l)
            {
                l += direction;
                color = oklch(l.clamp(0.0, 1.0), chroma, hue);
            }
            color
        });
        Self {
            dark,
            page,
            panel,
            ink,
            muted,
            grid: mix(panel, ink, GRID_INK),
            frame: mix(panel, ink, FRAME_INK),
            border: mix(panel, ink, BORDER_INK),
            palette,
        }
    }

    /// The palette colour at `place` ([`GREEN`], [`BLUE`], ...).
    pub(in crate::helpers::theme) const fn hue(&self, place: usize) -> Color {
        self.palette[place]
    }
}

/// An sRGB channel in linear light.
fn linear(channel: f32) -> f32 {
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// A linear channel in sRGB.
fn encoded(channel: f32) -> f32 {
    if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

/// `color` rounded to 8 bits per channel, opaque.
fn quantized(color: Color) -> Color {
    let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    Color::new(q(color.r), q(color.g), q(color.b), 1.0)
}

/// `color` in OKLab: lightness, a and b.
pub(in crate::helpers::theme) fn oklab(color: Color) -> [f32; 3] {
    let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// The linear sRGB channels of an OKLab colour, unclamped.
fn linear_rgb([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

/// An OKLab colour in sRGB, clamped and rounded to 8 bits.
fn from_oklab(lab: [f32; 3]) -> Color {
    let [r, g, b] = linear_rgb(lab).map(|c| encoded(c.clamp(0.0, 1.0)));
    quantized(Color::new(r, g, b, 1.0))
}

/// The OKLCH colour of lightness `l` and hue `hue` (radians) with as much
/// of `chroma` as sRGB holds at that lightness and hue.
fn oklch(l: f32, chroma: f32, hue: f32) -> Color {
    let lab = |c: f32| [l, c * hue.cos(), c * hue.sin()];
    let fits = |c: f32| {
        linear_rgb(lab(c))
            .iter()
            .all(|&channel| (-1e-4..=1.0 + 1e-4).contains(&channel))
    };
    if fits(chroma) {
        return from_oklab(lab(chroma));
    }
    let (mut inside, mut outside) = (0.0, chroma);
    for _ in 0..24 {
        let mid = 0.5 * (inside + outside);
        if fits(mid) {
            inside = mid;
        } else {
            outside = mid;
        }
    }
    from_oklab(lab(inside))
}

/// `from` moved toward `to` by `t` (0 to 1) in OKLab.
pub(in crate::helpers::theme) fn mix(from: Color, to: Color, t: f32) -> Color {
    let (a, b) = (oklab(from), oklab(to));
    from_oklab([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t))
}

/// The OKLab distance of two colours.
#[cfg(test)]
pub(in crate::helpers::theme) fn distance(a: Color, b: Color) -> f32 {
    let (a, b) = (oklab(a), oklab(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

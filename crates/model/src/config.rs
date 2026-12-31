use crate::color::Color;
use crate::colormap::ColorMap;
use crate::format::LabelFormat;
use crate::layer::{AnnotationLayer, LayerRef, OverlayLayer, Subplot};
use crate::layout::{ChartArea, Rect, Side};
use crate::line::LineStylePreset;
use crate::polar::PolarOptions;
pub use crate::probability::ProbabilityScale;
use crate::text::RichText;

mod axis_options;
mod picked_data;
#[cfg(feature = "serde")]
pub(crate) mod version;

pub use version_const::DOCUMENT_VERSION;
mod version_const {
    /// The version of the document JSON this release writes and the
    /// newest it reads (#499): the top-level `version` of a [`Config`](super::Config)
    /// and of a [`SeriesConfig`](crate::data_config::SeriesConfig).
    pub const DOCUMENT_VERSION: u32 = 1;
}

pub use axis_options::*;
pub use picked_data::*;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ChartTitleOptions {
    pub text: RichText,
    pub visible: bool,
    pub offset_x: f32,
    pub offset_y: f32,
    /// Height of the title band at the top of the chart area; the title sits
    /// on a baseline in it. The title helpers
    /// grow it through [`fit_chart_title_margin`] when the title is taller
    /// than the band; a value injected directly is kept as given.
    ///
    /// [`fit_chart_title_margin`]: crate::layout::fit_chart_title_margin
    pub top_margin: f32,
}

impl ChartTitleOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `ChartTitleOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::chart_title_options()
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: RichText) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::offset_x`], for chained construction.
    pub fn with_offset_x(mut self, offset_x: f32) -> Self {
        self.offset_x = offset_x;
        self
    }

    /// Sets [`Self::offset_y`], for chained construction.
    pub fn with_offset_y(mut self, offset_y: f32) -> Self {
        self.offset_y = offset_y;
        self
    }

    /// Sets [`Self::top_margin`], for chained construction.
    pub fn with_top_margin(mut self, top_margin: f32) -> Self {
        self.top_margin = top_margin;
        self
    }
}

impl ChartTitleOptions {
    /// A plain title in one style: the characters of `title` in `font`,
    /// `label_size * 1.5` high, in `color`, left-aligned, visible, with no
    /// offset and no band of its own (`top_margin` 0). This is the rich
    /// title the radial chart's legacy plain `title` stands for; once
    /// installed as its `chart_title` it is authoritative and the legacy
    /// string is ignored.
    pub fn from_legacy_plain(title: &str, font: &str, label_size: f32, color: Color) -> Self {
        Self {
            text: RichText {
                line_height_em: None,
                segments: title.chars().map(crate::text::RichSegment::plain).collect(),
                color,
                font_size: label_size * 1.5,
                font: font.into(),
                align: crate::text::TextAlign::Left,
            },
            visible: true,
            offset_x: 0.0,
            offset_y: 0.0,
            top_margin: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GridOptions {
    pub show_major_x: bool,
    pub major_x_color: Color,
    pub major_x_width: f32,
    pub major_x_style: LineStylePreset,

    pub show_major_y: bool,
    pub major_y_color: Color,
    pub major_y_width: f32,
    pub major_y_style: LineStylePreset,

    pub show_minor_x: bool,
    pub minor_x_color: Color,
    pub minor_x_width: f32,
    pub minor_x_style: LineStylePreset,

    pub show_minor_y: bool,
    pub minor_y_color: Color,
    pub minor_y_width: f32,
    pub minor_y_style: LineStylePreset,
}

impl GridOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `GridOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::grid_options()
    }

    /// Sets [`Self::show_major_x`], for chained construction.
    pub fn with_show_major_x(mut self, show_major_x: bool) -> Self {
        self.show_major_x = show_major_x;
        self
    }

    /// Sets [`Self::major_x_color`], for chained construction.
    pub fn with_major_x_color(mut self, major_x_color: Color) -> Self {
        self.major_x_color = major_x_color;
        self
    }

    /// Sets [`Self::major_x_width`], for chained construction.
    pub fn with_major_x_width(mut self, major_x_width: f32) -> Self {
        self.major_x_width = major_x_width;
        self
    }

    /// Sets [`Self::major_x_style`], for chained construction.
    pub fn with_major_x_style(mut self, major_x_style: LineStylePreset) -> Self {
        self.major_x_style = major_x_style;
        self
    }

    /// Sets [`Self::show_major_y`], for chained construction.
    pub fn with_show_major_y(mut self, show_major_y: bool) -> Self {
        self.show_major_y = show_major_y;
        self
    }

    /// Sets [`Self::major_y_color`], for chained construction.
    pub fn with_major_y_color(mut self, major_y_color: Color) -> Self {
        self.major_y_color = major_y_color;
        self
    }

    /// Sets [`Self::major_y_width`], for chained construction.
    pub fn with_major_y_width(mut self, major_y_width: f32) -> Self {
        self.major_y_width = major_y_width;
        self
    }

    /// Sets [`Self::major_y_style`], for chained construction.
    pub fn with_major_y_style(mut self, major_y_style: LineStylePreset) -> Self {
        self.major_y_style = major_y_style;
        self
    }

    /// Sets [`Self::show_minor_x`], for chained construction.
    pub fn with_show_minor_x(mut self, show_minor_x: bool) -> Self {
        self.show_minor_x = show_minor_x;
        self
    }

    /// Sets [`Self::minor_x_color`], for chained construction.
    pub fn with_minor_x_color(mut self, minor_x_color: Color) -> Self {
        self.minor_x_color = minor_x_color;
        self
    }

    /// Sets [`Self::minor_x_width`], for chained construction.
    pub fn with_minor_x_width(mut self, minor_x_width: f32) -> Self {
        self.minor_x_width = minor_x_width;
        self
    }

    /// Sets [`Self::minor_x_style`], for chained construction.
    pub fn with_minor_x_style(mut self, minor_x_style: LineStylePreset) -> Self {
        self.minor_x_style = minor_x_style;
        self
    }

    /// Sets [`Self::show_minor_y`], for chained construction.
    pub fn with_show_minor_y(mut self, show_minor_y: bool) -> Self {
        self.show_minor_y = show_minor_y;
        self
    }

    /// Sets [`Self::minor_y_color`], for chained construction.
    pub fn with_minor_y_color(mut self, minor_y_color: Color) -> Self {
        self.minor_y_color = minor_y_color;
        self
    }

    /// Sets [`Self::minor_y_width`], for chained construction.
    pub fn with_minor_y_width(mut self, minor_y_width: f32) -> Self {
        self.minor_y_width = minor_y_width;
        self
    }

    /// Sets [`Self::minor_y_style`], for chained construction.
    pub fn with_minor_y_style(mut self, minor_y_style: LineStylePreset) -> Self {
        self.minor_y_style = minor_y_style;
        self
    }
}

/// Hand-drawn ("sketch") render-mode parameters. Every field has a default —
/// JSON `{"mode":"sketch"}` alone enables the mode with stock values
/// (`serde(default = "crate::defaults::sketch_options")`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default = "crate::defaults::sketch_options"))]
#[non_exhaustive]
pub struct SketchOptions {
    /// Perpendicular path-displacement amplitude, in px. Default 1.5.
    pub amplitude_px: f32,
    /// Displacement wavelength, in px — one wobble per this arc length along
    /// the path. Default 60.0.
    pub wavelength_px: f32,
    /// Global seed. Same (config, data) → byte-identical output. Default 0.
    pub seed: u32,
}

impl SketchOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `SketchOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::sketch_options()
    }

    /// Sets [`Self::amplitude_px`], for chained construction.
    pub fn with_amplitude_px(mut self, amplitude_px: f32) -> Self {
        self.amplitude_px = amplitude_px;
        self
    }

    /// Sets [`Self::wavelength_px`], for chained construction.
    pub fn with_wavelength_px(mut self, wavelength_px: f32) -> Self {
        self.wavelength_px = wavelength_px;
        self
    }

    /// Sets [`Self::seed`], for chained construction.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }
}

/// Milkyway draw-style parameters. All fields have defaults — JSON
/// `{"mode":"milkyway"}` alone works. Lines render as star chains over
/// a soft nebula ribbon tinted with the series `line_color` (that ribbon is
/// what keeps multiple series distinguishable); star counts stay uniform per
/// arc length, while star colors stay physical (blackbody locus, population
/// mix follows the clump field).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::milkyway_options")
)]
#[non_exhaustive]
pub struct MilkywayOptions {
    /// Stars per 100 px of arc length. Default 14.0.
    pub star_density: f32,
    /// Nebula ribbon full width, in px ("두께"). Default 14.0.
    pub ribbon_width_px: f32,
    /// Ribbon brightness 0..1 — how strongly the series-colored haze shows
    /// behind the stars. Default 0.30 (thin).
    pub ribbon_intensity: f32,
    /// Global star size multiplier. Default 1.0.
    pub star_scale: f32,
    /// Global star brightness multiplier. Default 1.0.
    pub star_brightness: f32,
    /// Perpendicular star scatter σ from the path, in px. Larger reads more
    /// like a loose cluster, smaller tracks the data tighter. Default 2.5.
    pub spread_px: f32,
    /// Multiplier on the style's px-denominated STRUCTURE constants — the
    /// clump/population noise wavelength (90 px base) and binary-companion
    /// separation. This is what keeps the star texture resolution-invariant:
    /// export scaling multiplies it (and divides `star_density`)
    /// automatically; hosts that render a larger physical canvas (dpr > 1)
    /// should do the same. Default 1.0.
    pub structure_scale: f32,
    /// Luminosity-function slope: the exponent of the brightness power law.
    /// Higher → a larger fraction of faint small stars per bright anchor
    /// (real fields sit faint-heavy). Sensible range ~1.5..6. Default 3.0.
    pub faint_bias: f32,
    /// Decoration glow (line-light bloom) gain on axes/ticks/labels/titles.
    /// 0 disables the bloom. Default 0.55.
    pub glow: f32,
    /// Nebula cloud intensity multiplier for the space backdrop. 1.0 is the
    /// legibility-calibrated default (peak ≤ ~12/255 per channel); the
    /// painter keeps the panel center cleanest at any setting. Default 1.0.
    pub nebula: f32,
    /// Background dust-star density multiplier (1 px, far dimmer than data
    /// stars). 0 removes the dust. Default 1.0.
    pub dust: f32,
    /// Planet atmospheric rim-glow strength (the series color's only
    /// appearance on scatter planets). Default 0.34.
    pub planet_rim: f32,
    /// Global seed. Same (config, data) → identical output. Default 0.
    pub seed: u32,
}

impl MilkywayOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `MilkywayOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::milkyway_options()
    }

    /// Sets [`Self::star_density`], for chained construction.
    pub fn with_star_density(mut self, star_density: f32) -> Self {
        self.star_density = star_density;
        self
    }

    /// Sets [`Self::ribbon_width_px`], for chained construction.
    pub fn with_ribbon_width_px(mut self, ribbon_width_px: f32) -> Self {
        self.ribbon_width_px = ribbon_width_px;
        self
    }

    /// Sets [`Self::ribbon_intensity`], for chained construction.
    pub fn with_ribbon_intensity(mut self, ribbon_intensity: f32) -> Self {
        self.ribbon_intensity = ribbon_intensity;
        self
    }

    /// Sets [`Self::star_scale`], for chained construction.
    pub fn with_star_scale(mut self, star_scale: f32) -> Self {
        self.star_scale = star_scale;
        self
    }

    /// Sets [`Self::star_brightness`], for chained construction.
    pub fn with_star_brightness(mut self, star_brightness: f32) -> Self {
        self.star_brightness = star_brightness;
        self
    }

    /// Sets [`Self::spread_px`], for chained construction.
    pub fn with_spread_px(mut self, spread_px: f32) -> Self {
        self.spread_px = spread_px;
        self
    }

    /// Sets [`Self::structure_scale`], for chained construction.
    pub fn with_structure_scale(mut self, structure_scale: f32) -> Self {
        self.structure_scale = structure_scale;
        self
    }

    /// Sets [`Self::faint_bias`], for chained construction.
    pub fn with_faint_bias(mut self, faint_bias: f32) -> Self {
        self.faint_bias = faint_bias;
        self
    }

    /// Sets [`Self::glow`], for chained construction.
    pub fn with_glow(mut self, glow: f32) -> Self {
        self.glow = glow;
        self
    }

    /// Sets [`Self::nebula`], for chained construction.
    pub fn with_nebula(mut self, nebula: f32) -> Self {
        self.nebula = nebula;
        self
    }

    /// Sets [`Self::dust`], for chained construction.
    pub fn with_dust(mut self, dust: f32) -> Self {
        self.dust = dust;
        self
    }

    /// Sets [`Self::planet_rim`], for chained construction.
    pub fn with_planet_rim(mut self, planet_rim: f32) -> Self {
        self.planet_rim = planet_rim;
        self
    }

    /// Sets [`Self::seed`], for chained construction.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }
}

/// Constellation draw-style parameters. All fields have defaults. Only
/// `ScatterLine` series are drawn: PSF-rendered stars sit at the scatter data
/// points, connected by a translucent line.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default = "crate::defaults::constellation_options")
)]
#[non_exhaustive]
pub struct ConstellationOptions {
    /// Opacity applied to the point stars. Default 1.0.
    pub star_opacity: f32,
    /// Opacity applied to the connecting line. Default 0.45.
    pub line_opacity: f32,
}

impl ConstellationOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `ConstellationOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::constellation_options()
    }

    /// Sets [`Self::star_opacity`], for chained construction.
    pub fn with_star_opacity(mut self, star_opacity: f32) -> Self {
        self.star_opacity = star_opacity;
        self
    }

    /// Sets [`Self::line_opacity`], for chained construction.
    pub fn with_line_opacity(mut self, line_opacity: f32) -> Self {
        self.line_opacity = line_opacity;
        self
    }
}

/// UI-facing metadata for one stylized-mode parameter.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StyleParamSpec {
    /// JSON field name inside the `draw_style` object.
    pub key: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// Integer-valued (e.g. `seed`) — hosts render a stepper, not a slider.
    pub integer: bool,
}

const fn spec(key: &'static str, min: f64, max: f64, default: f64) -> StyleParamSpec {
    StyleParamSpec {
        key,
        min,
        max,
        default,
        integer: false,
    }
}

const fn spec_int(key: &'static str, min: f64, max: f64, default: f64) -> StyleParamSpec {
    StyleParamSpec {
        key,
        min,
        max,
        default,
        integer: true,
    }
}

impl SketchOptions {
    /// Parameter metadata for hosts — see [`StyleParamSpec`]. A model test
    /// pins each `default` to [`Default`], so the two cannot drift.
    pub const PARAM_SPECS: &'static [StyleParamSpec] = &[
        spec("amplitude_px", 0.0, 8.0, 1.5),
        spec("wavelength_px", 10.0, 200.0, 60.0),
        spec_int("seed", 0.0, 9999.0, 0.0),
    ];
}

impl MilkywayOptions {
    /// Parameter metadata for hosts — see [`StyleParamSpec`]. A model test
    /// pins each `default` to [`Default`], so the two cannot drift.
    pub const PARAM_SPECS: &'static [StyleParamSpec] = &[
        spec("star_density", 0.0, 120.0, 14.0),
        spec("ribbon_width_px", 2.0, 40.0, 14.0),
        spec("ribbon_intensity", 0.0, 1.0, 0.30),
        spec("star_scale", 0.3, 3.0, 1.0),
        spec("star_brightness", 0.0, 4.0, 1.0),
        spec("spread_px", 0.0, 10.0, 2.5),
        spec("structure_scale", 0.25, 4.0, 1.0),
        spec("faint_bias", 0.5, 24.0, 3.0),
        spec("glow", 0.0, 1.5, 0.55),
        spec("nebula", 0.0, 1.5, 1.0),
        spec("dust", 0.0, 3.0, 1.0),
        spec("planet_rim", 0.0, 1.0, 0.34),
        spec_int("seed", 0.0, 9999.0, 0.0),
    ];
}

impl ConstellationOptions {
    /// Parameter metadata for hosts -- see [`StyleParamSpec`]. A model test
    /// pins each `default` to [`Default`], so the two cannot drift.
    pub const PARAM_SPECS: &'static [StyleParamSpec] = &[
        spec("star_opacity", 0.0, 1.0, 1.0),
        spec("line_opacity", 0.0, 1.0, 0.45),
    ];
}

/// Chart-global render style. `Precise` is the default scientific path;
/// every other variant is an opt-in stylized mode with its own GPU
/// pipeline variants and decoration stroker.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "mode", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum DrawStyle {
    Precise,
    Sketch(SketchOptions),
    Milkyway(MilkywayOptions),
    Constellation(ConstellationOptions),
}

impl DrawStyle {
    /// True for the default scientific path (used by serde skip).
    pub fn is_precise(&self) -> bool {
        matches!(self, DrawStyle::Precise)
    }
    /// Sketch parameters when the sketch style is active.
    pub fn sketch(&self) -> Option<&SketchOptions> {
        match self {
            DrawStyle::Sketch(s) => Some(s),
            _ => None,
        }
    }
    /// Milkyway parameters when the milkyway style is active.
    pub fn milkyway(&self) -> Option<&MilkywayOptions> {
        match self {
            DrawStyle::Milkyway(c) => Some(c),
            _ => None,
        }
    }
    /// Constellation parameters when the constellation style is active.
    pub fn constellation(&self) -> Option<&ConstellationOptions> {
        match self {
            DrawStyle::Constellation(c) => Some(c),
            _ => None,
        }
    }

    /// Every mode tag, in declaration order — the values valid as the JSON
    /// `"mode"` of `draw_style`.
    pub fn mode_tags() -> &'static [&'static str] {
        &["precise", "sketch", "milkyway", "constellation"]
    }

    /// Parameter metadata for one mode tag. `precise` has no parameters
    /// (empty slice); unknown tags yield `None`. Hosts generate their
    /// parameter UI (sliders/steppers) from this instead of hardcoding
    /// ranges.
    pub fn param_specs_for_mode(mode: &str) -> Option<&'static [StyleParamSpec]> {
        match mode {
            "precise" => Some(&[]),
            "sketch" => Some(SketchOptions::PARAM_SPECS),
            "milkyway" => Some(MilkywayOptions::PARAM_SPECS),
            "constellation" => Some(ConstellationOptions::PARAM_SPECS),
            _ => None,
        }
    }
}

/// Where the colourbar sits along its side when it is shorter than the data
/// area (`length_frac < 1`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BarAlign {
    /// Top for a vertical bar, left for a horizontal one.
    Start,
    Center,
    /// Bottom for a vertical bar, right for a horizontal one.
    End,
}

/// The colourbar — and, because it owns the z axis, the chart's only z scale.
///
/// `axis` is the whole point. It is the same [`AxisOptions`] the four chart
/// axes use, so `scale` (including `Logarithmic`), `min` / `max`,
/// `major_spacing`, `minor_count`, `label_style` (including
/// [`LabelFormat::Power`]), `tick`, and `title_option` all mean here exactly
/// what they mean there — and tick generation, label formatting, and log
/// handling are the same code, not a parallel implementation that drifts.
///
/// `axis.min` / `axis.max` are the authority on the z range. A helper may fill
/// them in from column statistics (matrix z values, or the value columns of
/// point and vector colour maps), the way [`AxisOptions::auto_ticks`] fills in
/// spacing, but nothing else stores a z range.
///
/// Consequences:
///
/// - A `Heatmap` / `Contour` / `HeatmapContour` series, a series whose
///   scatter style sets `point_color_map` and a vector series whose style
///   sets `color_map` require this to be `Some`. Without it there is no z
///   range and no colormap anywhere, so there is no value or colour to draw —
///   the renderer rejects the series rather than inventing one.
/// - To hide the bar, set `visible: false`. The options stay, those series
///   still render, and the band is given back to the data area.
/// - There is therefore **one z scale per chart**. Every heatmap, contour and
///   colour-mapped scatter or vector series in one chart shares it; a chart
///   cannot have two colourbars with different scales.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct ColorBarOptions {
    /// False draws nothing and reserves no band. Field and colour-mapped
    /// series still render.
    pub visible: bool,
    /// Which margin the bar occupies. `Left` / `Right` give a vertical bar,
    /// `Top` / `Bottom` a horizontal one, and this alone decides which.
    ///
    /// The discrete half of the bar's placement, the way
    /// [`Legend::corner`](crate::legend::Legend::corner) is for the legend box;
    /// `offset_x` / `offset_y` are the continuous half.
    pub side: Side,
    /// The strip's short dimension: width for a vertical bar, height for a
    /// horizontal one.
    pub thickness_px: f32,
    /// Space between the strip and the band of the chart axis on the same
    /// side (that axis' ticks and labels next to the data area).
    pub gap_px: f32,
    /// Strip length as a fraction of the data area's length along its side.
    pub length_frac: f32,
    pub align: BarAlign,
    /// Free offset from the `side` + `align` anchor, in screen pixels — the
    /// same contract as `Legend::offset_{x,y}` and the title / label offsets:
    /// **margin-noncontributing**, so nudging the bar moves it without
    /// reflowing the data area under the pointer.
    ///
    /// This is where a drag accumulates: it is the continuous position the
    /// selection / drag / resize machinery moves, as for every other piece of
    /// chrome.
    pub offset_x: f32,
    pub offset_y: f32,
    pub colormap: ColorMap,
    /// Colour for z values the ramp cannot place: NaN, infinities, and
    /// non-positive z on a logarithmic colourbar. Fully transparent by default
    /// — "missing" reads as absent rather than as some particular value.
    pub nan_color: Color,
    pub border_color: Color,
    pub border_width: f32,
    /// The z axis. See the type docs — this is the SSoT for the z range.
    pub axis: AxisOptions,
}

impl ColorBarOptions {
    /// The documented default, built without the `helpers` feature: the
    /// value `ColorBarOptions::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::host_color_bar_options()
    }

    /// Sets [`Self::visible`], for chained construction.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Sets [`Self::side`], for chained construction.
    pub fn with_side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Sets [`Self::thickness_px`], for chained construction.
    pub fn with_thickness_px(mut self, thickness_px: f32) -> Self {
        self.thickness_px = thickness_px;
        self
    }

    /// Sets [`Self::gap_px`], for chained construction.
    pub fn with_gap_px(mut self, gap_px: f32) -> Self {
        self.gap_px = gap_px;
        self
    }

    /// Sets [`Self::length_frac`], for chained construction.
    pub fn with_length_frac(mut self, length_frac: f32) -> Self {
        self.length_frac = length_frac;
        self
    }

    /// Sets [`Self::align`], for chained construction.
    pub fn with_align(mut self, align: BarAlign) -> Self {
        self.align = align;
        self
    }

    /// Sets [`Self::offset_x`], for chained construction.
    pub fn with_offset_x(mut self, offset_x: f32) -> Self {
        self.offset_x = offset_x;
        self
    }

    /// Sets [`Self::offset_y`], for chained construction.
    pub fn with_offset_y(mut self, offset_y: f32) -> Self {
        self.offset_y = offset_y;
        self
    }

    /// Sets [`Self::colormap`], for chained construction.
    pub fn with_colormap(mut self, colormap: ColorMap) -> Self {
        self.colormap = colormap;
        self
    }

    /// Sets [`Self::nan_color`], for chained construction.
    pub fn with_nan_color(mut self, nan_color: Color) -> Self {
        self.nan_color = nan_color;
        self
    }

    /// Sets [`Self::border_color`], for chained construction.
    pub fn with_border_color(mut self, border_color: Color) -> Self {
        self.border_color = border_color;
        self
    }

    /// Sets [`Self::border_width`], for chained construction.
    pub fn with_border_width(mut self, border_width: f32) -> Self {
        self.border_width = border_width;
        self
    }

    /// Sets [`Self::axis`], for chained construction.
    pub fn with_axis(mut self, axis: AxisOptions) -> Self {
        self.axis = axis;
        self
    }
}

impl ColorBarOptions {
    /// Where `z` falls on the ramp, in `[0, 1]`, or `None` when the ramp cannot
    /// place it — draw those with [`Self::nan_color`].
    ///
    /// This is **the** z→colour normalization. The CPU colourbar strip and the
    /// GPU field, colour-mapped scatter and vector shaders all go through this
    /// formula, so a cell or marker and the tick beside it cannot disagree
    /// about what a value looks like:
    ///
    /// ```text
    /// linear: t = (z - min) / (max - min)
    /// log:    t = (log10 z - log10 min) / (log10 max - log10 min)
    /// ```
    ///
    /// clamped to `[0, 1]`. `None` for a non-finite `z` (NaN or an infinity),
    /// for a non-positive `z` on a logarithmic bar (no logarithm to take), and
    /// for a non-finite or degenerate range.
    ///
    /// Two things it deliberately does **not** do:
    ///
    /// - It does not clamp an unplaceable value to an endpoint. "Missing" and
    ///   "smallest" are different facts, and `nan_color` is how the second one
    ///   stays distinguishable.
    /// - It does not apply `axis.inverted`. Inverting an axis moves where a
    ///   value is *drawn*; it does not change which colour that value has. The
    ///   strip's screen ends swap, its ramp does not reverse.
    pub fn normalized_z(&self, z: f64) -> Option<f32> {
        let axis = &self.axis;
        if !z.is_finite() || !axis.min.is_finite() || !axis.max.is_finite() {
            return None;
        }
        let (value, low, high) = match axis.scale {
            AxisScale::Linear => (z, axis.min, axis.max),
            AxisScale::Logarithmic => {
                if z <= 0.0 || axis.min <= 0.0 || axis.max <= 0.0 {
                    return None;
                }
                (z.log10(), axis.min.log10(), axis.max.log10())
            }
            // Refused on a colourbar axis (#209): no colour.
            AxisScale::Probability(_) => return None,
            // Refused on a colourbar axis (#699).
            AxisScale::WebMercator => return None,
        };
        let span = high - low;
        if span <= 0.0 {
            return None;
        }
        Some((((value - low) / span) as f32).clamp(0.0, 1.0))
    }

    /// The colour for `z`: the ramp where it can be placed, `nan_color` where it
    /// cannot.
    pub fn color_for_z(&self, z: f64) -> Color {
        match self.normalized_z(z) {
            Some(t) => self.colormap.sample(t),
            None => self.nan_color,
        }
    }
}

/// A chart document. Its JSON carries a top-level `version`
/// ([`DOCUMENT_VERSION`], #499): written on every save, and read as the
/// current version when absent, as in every document written before it. A
/// subplot's nested config is written without one.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(remote = "Self")
)]
#[non_exhaustive]
pub struct Config {
    pub chart_area: ChartArea,
    pub top_x: AxisOptions,
    pub bottom_x: AxisOptions,
    pub left_y: AxisOptions,
    pub right_y: AxisOptions,
    pub chart_title: ChartTitleOptions,
    pub grid: GridOptions,
    pub legend: Legend,
    /// The selected points, bins, cells, contour pieces and value labels,
    /// and how they are highlighted: the chart's one selection (#160).
    ///
    /// A document written before 0.19 may also carry `picked_points`, the
    /// former point-only selection. It is read into this field: its points
    /// become [`PickedDataRef::Point`] refs after the ones `picked_data`
    /// lists, and its ring colour, width and radius become the highlight's
    /// when the document has no `picked_data`. Only `picked_data` is
    /// written.
    #[cfg_attr(feature = "serde", serde(flatten, with = "picked_data_wire"))]
    pub picked_data: Option<DataSelectionsConfig>,
    /// The colourbar and, with it, the chart's z scale. `None` (key absent in
    /// JSON) is a chart with no z dimension — the shape of every document
    /// written before field series existed.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub colorbar: Option<ColorBarOptions>,
    /// The size legend (#798): sample markers explaining one series'
    /// `point_size_map`, read from the series where it is drawn. `None`
    /// (key absent in JSON) draws none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub size_legend: Option<crate::size_legend::SizeLegend>,
    /// Chart-global render style. `Precise` (default, key absent in JSON) is
    /// identical to current rendering; every other variant is an opt-in
    /// stylized mode. No per-series mixing.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::draw_style",
            skip_serializing_if = "DrawStyle::is_precise"
        )
    )]
    pub draw_style: DrawStyle,
    /// The coordinate system: rectangular (the default, no key in JSON),
    /// polar, ternary, a 3D box or parallel axes, exactly one (#160).
    /// Written as the one key `polar`, `ternary`, `view_3d` or `parallel`
    /// it has always been written as. Read and set one system through
    /// [`Config::polar`] / [`Config::set_polar`] and their siblings.
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub(crate) coordinates: crate::coordinates::Coordinates,
    /// Overlay layers over the shared data area, each scaling the series it
    /// lists by axes of its own (a Y axis on the right and, with `link_x`
    /// off, an X axis on the top) or by the parent's. Empty (key absent in
    /// JSON) is the single-layer chart every document had before the field.
    /// The renderer expands the document into one internal panel per layer
    /// with [`Config::expand`]; see [`OverlayLayer`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub overlays: Vec<OverlayLayer>,
    /// More charts drawn in the same document, each with its own chart area
    /// and its own axes; axes are shared only through a subplot's links.
    /// Empty (key absent in JSON) is the single chart every document had
    /// before the field. See [`Subplot`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub subplots: Vec<Subplot>,
    /// The layer that receives pointer interaction. `Base` (default, key
    /// absent in JSON) is the chart's own series, axes and decorations. Drawn
    /// pixels do not depend on this field; only hit-map registration and
    /// selection chrome do. An `Overlay` or `Subplot` index past the end of its
    /// list reads as `Base`; a `SubplotOverlay` reads as `Base` when its
    /// subplot is missing and as that subplot when only its overlay is
    /// ([`Config::active_layer`]).
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::layer_ref",
            skip_serializing_if = "LayerRef::is_base"
        )
    )]
    pub(crate) active_layer: LayerRef,
    /// The dedicated annotation layer. Default (key absent in JSON) is a
    /// visible, empty layer.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "crate::defaults::annotation_layer",
            skip_serializing_if = "AnnotationLayer::is_default"
        )
    )]
    pub annotations: AnnotationLayer,
    /// How the category bar series of a layer share its categorical axis:
    /// side by side, stacked or stacked to 100 %, the bar direction, the
    /// group width and the gap
    /// ([`BarGroups`](crate::data_config::BarGroups)). `None` (key absent in
    /// JSON) reads as the documented default, resolved by
    /// [`Config::effective_bar_groups`]. It applies to the base layer
    /// and to every overlay, whose category bar series form groups of their
    /// own; a subplot has its own field. Charts without
    /// [`DataRenderType::CategoryBars`](crate::data_config::DataRenderType::CategoryBars)
    /// series ignore it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub(crate) bar_groups: Option<crate::data_config::BarGroups>,
    /// Offset spectra: line series drawn shifted from each other by a step
    /// per member, in stacking order
    /// ([`LineOffsets`](crate::data_config::LineOffsets)). `None` (key
    /// absent in JSON) draws every series where its values are. The members
    /// are series of this chart's base layer or of its overlays; a subplot
    /// has its own field. The renderer draws each member as an internal
    /// panel of its own ([`Config::expand`]); the shift is a display
    /// parameter and reported values stay unshifted.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub line_offsets: Option<crate::data_config::LineOffsets>,
    /// A fill under the data area, below the grid (#203). `None` (key absent
    /// in JSON) leaves the plot transparent, as every chart before the
    /// field. An inset subplot sets it so the parent's grid and data do not
    /// show through.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub plot_background: Option<crate::color::Color>,
    /// Whether markers are clipped to the data area (#895). `None` (key
    /// absent in JSON) and `Some(true)` clip them at its edge, as every
    /// chart before the field. `Some(false)` draws a marker whose centre
    /// lies inside the axis ranges whole, also the part that reaches past
    /// the data area (into the axis band, or into a broken axis' gap), and
    /// keeps a marker whose centre lies outside them hidden. Lines, fills,
    /// error bars, value labels and every other mark stay clipped. Picks
    /// and exports follow the drawing. Only a rectangular chart takes
    /// `Some(false)`; overlay layers draw with their chart's value, a
    /// subplot with its own.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub clip_markers: Option<bool>,
    /// A fill over the whole chart area, under everything else the chart
    /// draws (#265). `None` (key absent in JSON) leaves the chart area
    /// transparent, as every chart before the field: the host's clear colour
    /// or an export's clear colour shows through. A subplot fills its own chart area from its own config;
    /// overlay layers draw none. The Milkyway style's deep-space backdrop
    /// takes this slot, as it takes the plot fill's.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub background: Option<crate::color::Color>,
    /// Whether the chart keeps its layout (the axis bands, the title band
    /// and the legend's clearance, everything [`crate::layout::auto_layout`]
    /// writes) fitted to its content, or draws it as stored (#357).
    /// `Fixed` (default, key absent in JSON) is drawn exactly as stored:
    /// every document written before the field. A new chart is `Fitted`;
    /// see [`LayoutState`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "LayoutState::is_fixed")
    )]
    pub layout_state: LayoutState,
    /// Whether a decoration drag snaps to the chart and plot centres, its
    /// axis' centre line and the other movable elements, with guides shown
    /// while it drags (#440). `None` (key absent in JSON) is on; read it
    /// with [`Config::snaps_while_dragging`]. An interaction option: drawn
    /// and exported pixels do not depend on it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub(crate) snap_to_guides: Option<bool>,
    /// The tracks docked to this chart's sides when it is drawn as a
    /// resolved panel (#647): logical pixels its decorations on each side
    /// are moved out by, `[top, bottom, left, right]`. A display parameter
    /// derived from the document's docks by [`Config::subplot_config`] and
    /// the expansion, written only into those derived configs and never into
    /// the document, which keeps all zero; never serialized. A document's
    /// own config reads its docks from its subplot list instead
    /// ([`Config::docked_band`]).
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(crate) docked_bands: crate::layout::DockedBands,
}

impl Config {
    /// The documented default, built without the `helpers` feature: the
    /// value `Config::default()` gives where that feature is on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        crate::defaults::host_config()
    }

    /// Sets [`Self::chart_area`], for chained construction.
    pub fn with_chart_area(mut self, chart_area: ChartArea) -> Self {
        self.chart_area = chart_area;
        self
    }

    /// Sets [`Self::top_x`], for chained construction.
    pub fn with_top_x(mut self, top_x: AxisOptions) -> Self {
        self.top_x = top_x;
        self
    }

    /// Sets [`Self::bottom_x`], for chained construction.
    pub fn with_bottom_x(mut self, bottom_x: AxisOptions) -> Self {
        self.bottom_x = bottom_x;
        self
    }

    /// Sets [`Self::left_y`], for chained construction.
    pub fn with_left_y(mut self, left_y: AxisOptions) -> Self {
        self.left_y = left_y;
        self
    }

    /// Sets [`Self::right_y`], for chained construction.
    pub fn with_right_y(mut self, right_y: AxisOptions) -> Self {
        self.right_y = right_y;
        self
    }

    /// Sets [`Self::chart_title`], for chained construction.
    pub fn with_chart_title(mut self, chart_title: ChartTitleOptions) -> Self {
        self.chart_title = chart_title;
        self
    }

    /// Sets [`Self::grid`], for chained construction.
    pub fn with_grid(mut self, grid: GridOptions) -> Self {
        self.grid = grid;
        self
    }

    /// Sets [`Self::legend`], for chained construction.
    pub fn with_legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }

    /// Sets [`Self::picked_data`], for chained construction.
    pub fn with_picked_data(mut self, picked_data: Option<DataSelectionsConfig>) -> Self {
        self.picked_data = picked_data;
        self
    }

    /// Sets [`Self::colorbar`], for chained construction.
    pub fn with_colorbar(mut self, colorbar: Option<ColorBarOptions>) -> Self {
        self.colorbar = colorbar;
        self
    }

    /// Sets [`Self::draw_style`], for chained construction.
    pub fn with_draw_style(mut self, draw_style: DrawStyle) -> Self {
        self.draw_style = draw_style;
        self
    }

    /// Sets the coordinate system ([`Config::coordinates`]), for chained
    /// construction.
    pub fn with_coordinates(mut self, coordinates: crate::coordinates::Coordinates) -> Self {
        self.coordinates = coordinates;
        self
    }

    /// Sets [`Self::overlays`], for chained construction.
    pub fn with_overlays(mut self, overlays: Vec<OverlayLayer>) -> Self {
        self.overlays = overlays;
        self
    }

    /// Sets [`Self::subplots`], for chained construction.
    pub fn with_subplots(mut self, subplots: Vec<Subplot>) -> Self {
        self.subplots = subplots;
        self
    }

    /// Stores the interaction layer as given, for chained construction. Read
    /// it with [`Config::active_layer`], which applies the out-of-range
    /// fallback; [`Config::set_active_layer`] stores the resolved layer.
    pub fn with_active_layer(mut self, active_layer: LayerRef) -> Self {
        self.active_layer = active_layer;
        self
    }

    /// Sets [`Self::annotations`], for chained construction.
    pub fn with_annotations(mut self, annotations: AnnotationLayer) -> Self {
        self.annotations = annotations;
        self
    }

    /// Sets how category bar series share their axis
    /// ([`Config::set_bar_groups`]), for chained construction.
    pub fn with_bar_groups(mut self, bar_groups: Option<crate::data_config::BarGroups>) -> Self {
        self.bar_groups = bar_groups;
        self
    }

    /// Sets [`Self::line_offsets`], for chained construction.
    pub fn with_line_offsets(
        mut self,
        line_offsets: Option<crate::data_config::LineOffsets>,
    ) -> Self {
        self.line_offsets = line_offsets;
        self
    }

    /// Sets [`Self::plot_background`], for chained construction.
    pub fn with_plot_background(mut self, plot_background: Option<crate::color::Color>) -> Self {
        self.plot_background = plot_background;
        self
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, background: Option<crate::color::Color>) -> Self {
        self.background = background;
        self
    }

    /// Sets [`Self::layout_state`], for chained construction.
    pub fn with_layout_state(mut self, layout_state: LayoutState) -> Self {
        self.layout_state = layout_state;
        self
    }

    /// Sets whether decoration drags snap to guides, for chained
    /// construction ([`Config::set_snaps_while_dragging`]).
    pub fn with_snaps_while_dragging(mut self, on: bool) -> Self {
        self.set_snaps_while_dragging(on);
        self
    }
}

/// Who owns a chart's layout: the margins, axis bands, title band and
/// legend clearance [`crate::layout::auto_layout`] writes (#357).
///
/// The layout is fitted when a chart object is created and when a chart
/// edit changes what it holds, never when it is drawn or exported: every
/// draw and export draws the stored config as it is. The state says
/// whether those fits happen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum LayoutState {
    /// The layout is the stored one and is never fitted on its own: a
    /// document read from JSON without the field, a layout the user moved
    /// (a successful [`Config::nudge`], which every decoration drag and
    /// plot-area drag or resize goes through) or placed
    /// ([`Config::fit_to_data_area`]). An explicit fit
    /// ([`crate::layout::auto_layout`]) keeps it `Fixed`.
    #[default]
    Fixed,
    /// The chart keeps the layout fitted to its content: creating a chart
    /// object from the config (the renderer's `Chart::new`,
    /// `Renderer::register_chart`, the WASM kernel) fits it, and so does
    /// every chart edit that changes what the layout holds (titles, ranges,
    /// legend, themes). A new chart starts here: `Chart::sized`, the
    /// helpers' `config_for_series` and default parallel config, and a
    /// document converted with its `text_sizes`.
    Fitted,
}

impl LayoutState {
    /// Whether the state is [`Self::Fixed`], the default.
    pub fn is_fixed(&self) -> bool {
        *self == Self::Fixed
    }

    /// Whether the chart keeps the layout fitted ([`Self::Fitted`]).
    pub fn is_fitted(&self) -> bool {
        *self == Self::Fitted
    }
}

impl Config {
    /// Whether markers are clipped to the data area (#895): on unless the
    /// document stores `"clip_markers": false` ([`Self::clip_markers`]).
    pub fn clips_markers(&self) -> bool {
        self.clip_markers != Some(false)
    }

    /// Whether decoration drags snap to guides (#440): on unless the
    /// document stores `"snap_to_guides": false`.
    pub fn snaps_while_dragging(&self) -> bool {
        self.snap_to_guides.unwrap_or(true)
    }

    /// Turn decoration snapping on or off (#440). Off is stored as
    /// `"snap_to_guides": false`; on is stored as the absent key, the
    /// default.
    pub fn set_snaps_while_dragging(&mut self, on: bool) {
        self.snap_to_guides = (!on).then_some(false);
    }

    /// The coordinate system: rectangular, polar, ternary, a 3D box or
    /// parallel axes. Read and set one system through [`Config::polar`] /
    /// [`Config::set_polar`] and their siblings, or the whole value through
    /// [`Config::set_coordinates`].
    pub fn coordinates(&self) -> &crate::coordinates::Coordinates {
        &self.coordinates
    }

    /// Replace the coordinate system.
    pub fn set_coordinates(&mut self, coordinates: crate::coordinates::Coordinates) {
        self.coordinates = coordinates;
    }

    /// The stored group layout of the category bar series, `None` when the
    /// document leaves it to the default. Drawing reads
    /// [`Config::effective_bar_groups`], which resolves `None`.
    pub fn bar_groups(&self) -> Option<&crate::data_config::BarGroups> {
        self.bar_groups.as_ref()
    }

    /// Store the group layout of the category bar series; `None` leaves it
    /// to the documented default.
    pub fn set_bar_groups(&mut self, bar_groups: Option<crate::data_config::BarGroups>) {
        self.bar_groups = bar_groups;
    }

    /// The group layout to edit, the documented default stored first when
    /// the document has none.
    pub fn bar_groups_mut(&mut self) -> &mut crate::data_config::BarGroups {
        self.bar_groups
            .get_or_insert_with(crate::defaults::bar_groups)
    }

    /// The areas a decoration drag snaps to the centres of (#440): the
    /// chart area and, where the chart has one, its data area.
    pub fn snap_areas(&self) -> crate::layout::SnapAreas {
        crate::layout::SnapAreas {
            chart: Some(crate::layout::RectF::from_rect(&self.chart_area.0)),
            plot: self
                .data_area()
                .ok()
                .map(|area| crate::layout::RectF::from_rect(&area.0)),
        }
    }

    /// Multiply every **pixel-based visual dim** by `scale`. Data ranges, colors,
    /// and scale enums are untouched. For resolution-invariant high-DPI export.
    ///
    /// The result is a drawing at `scale`, not a document: its sizes may fall
    /// outside the limits a document is validated against, such as the 6..160
    /// px of an annotation text (#799). To show a document smaller or larger,
    /// use a display or export scale, which scales after validation.
    pub fn scaled(&self, scale: f32) -> Self {
        let mut c = self.clone();
        c.scale_in_place(scale);
        c
    }

    /// [`Self::scaled`] in place: every pixel dimension is multiplied by
    /// `s`; data values, colours, enums and fractions are left as they are.
    pub fn scale_in_place(&mut self, s: f32) {
        // Every field of the chart is named below, so a new one is a decision
        // here: scaled when it is a pixel dimension, written as `name: _` when
        // it is a data value, a colour, an enum or a fraction.
        let Config {
            chart_area,
            top_x,
            bottom_x,
            left_y,
            right_y,
            chart_title,
            grid,
            legend,
            picked_data,
            colorbar,
            size_legend,
            draw_style,
            // A ternary switch, a 3D camera (angles, a distance in box
            // half-diagonals, relative lengths) and the polar options hold
            // no pixel dimension; a parallel axis' label offsets are logical
            // pixels, scaled below.
            coordinates,
            overlays,
            subplots,
            // Which layer receives the pointer: not a dimension.
            active_layer: _,
            annotations,
            bar_groups,
            // Steps in data units (or decades) and series ids: not a
            // dimension.
            line_offsets: _,
            plot_background: _,
            // A switch: not a dimension.
            clip_markers: _,
            background: _,
            // Who owns the layout: set below.
            layout_state,
            // An interaction option: not a dimension.
            snap_to_guides: _,
            // Pixels.
            docked_bands,
        } = self;
        for band in docked_bands.sides.iter_mut() {
            *band *= s;
        }
        // The annulus is a fraction: not a dimension.
        docked_bands.ring *= s;
        // A scaled config is a drawing of the layout at another scale (an
        // export, a display): it is drawn as it is, never fitted again at
        // the scaled size (#357), so 2x stays 1x scaled.
        *layout_state = LayoutState::Fixed;
        // A parallel axis's labels sit to its left with the fixed label gap,
        // as `left_y`'s: its scaled offset makes up the gap as
        // `scale_label_gap` does.
        if let crate::coordinates::Coordinates::Parallel(parallel) = coordinates {
            let extra = (s - 1.0) * crate::layout::LABEL_GAP;
            for axis in &mut parallel.axes {
                axis.label_offset[0] = axis.label_offset[0] * s - extra;
                axis.label_offset[1] *= s;
            }
        }

        let scale_u32 = |v: u32| ((v as f32) * s).round() as u32;
        let ChartArea(Rect {
            x,
            y,
            width,
            height,
        }) = chart_area;
        *x = scale_u32(*x);
        *y = scale_u32(*y);
        *width = scale_u32(*width);
        *height = scale_u32(*height);

        let ChartTitleOptions {
            text,
            visible: _,
            offset_x,
            offset_y,
            top_margin,
        } = chart_title;
        scale_rich_text(text, s);
        *top_margin *= s;
        *offset_x *= s;
        *offset_y *= s;

        // The polar options are angles, an angle unit and a fraction of the
        // outer radius: none of them is a pixel dimension.
        let polar = match coordinates.polar() {
            Some(PolarOptions {
                zero_angle_degrees: _,
                clockwise: _,
                angle_unit: _,
                sector: _,
                inner_radius_fraction: _,
                interpolation: _,
                radial_label_angle_degrees: _,
                // A ring shape, not a pixel dimension.
                grid_shape: _,
                // A switch.
                hide_first_radius_label: _,
                // A count of labels.
                radius_labels_skipped: _,
            }) => true,
            None => false,
        };
        for (axis, side) in [
            (top_x, Side::Top),
            (bottom_x, Side::Bottom),
            (left_y, Side::Left),
            (right_y, Side::Right),
        ] {
            scale_axis_in_place(axis, s);
            // Ternary and 3D box labels keep a font-relative gap, which
            // scales with the font: no fixed gap to make up for.
            if coordinates.ternary().is_none() && coordinates.view_3d().is_none() {
                scale_label_gap(axis, &side, polar, s);
            }
        }

        let GridOptions {
            show_major_x: _,
            major_x_color: _,
            major_x_width,
            major_x_style: _,
            show_major_y: _,
            major_y_color: _,
            major_y_width,
            major_y_style: _,
            show_minor_x: _,
            minor_x_color: _,
            minor_x_width,
            minor_x_style: _,
            show_minor_y: _,
            minor_y_color: _,
            minor_y_width,
            minor_y_style: _,
        } = grid;
        *major_x_width *= s;
        *major_y_width *= s;
        *minor_x_width *= s;
        *minor_y_width *= s;

        scale_legend_in_place(legend, s);
        if let Some(size_legend) = size_legend.as_mut() {
            scale_size_legend_in_place(size_legend, s);
        }

        // Overlay layers carry their own axis and optional legend; both are
        // pixel-dimensioned like the parent's and scale by the same rules.
        for overlay in overlays {
            let OverlayLayer {
                y_axis,
                // Link flags.
                link_x: _,
                x_axis,
                link_y: _,
                // Series ids.
                series: _,
                legend,
            } = overlay;
            scale_axis_in_place(y_axis, s);
            scale_label_gap(y_axis, &Side::Right, false, s);
            // Scaled whether or not it is drawn, so unlinking keeps the scale.
            scale_axis_in_place(x_axis, s);
            scale_label_gap(x_axis, &Side::Top, false, s);
            if let Some(legend) = legend.as_mut() {
                scale_legend_in_place(legend, s);
            }
        }

        // A subplot is a chart of its own, scaled by the same rules; its
        // chart area scales with the same rounding as the parent's.
        for subplot in subplots {
            let Subplot {
                config,
                // Series ids and link targets.
                series: _,
                link_x: _,
                link_y: _,
                // The marker's line width is pixels.
                marker,
                // A mode; the factor is a ratio of two chart areas, both
                // scaled here.
                text_scale: _,
                // Fractions of the parent's plot: a ratio.
                anchor: _,
                // Pixels.
                dock,
            } = subplot;
            config.scale_in_place(s);
            if let Some(dock) = dock.as_mut() {
                dock.gap *= s;
                dock.thickness *= s;
            }
            if let Some(marker) = marker.as_mut() {
                marker.line.width *= s;
            }
        }

        if let Some(picked_data) = picked_data.as_mut() {
            let DataSelectionsConfig {
                visible: _,
                refs: _,
                highlight_color: _,
                outline_width_px,
                point_radius_extra_px,
                contour_width_extra_px,
                // An opacity, not a length.
                rows_look: _,
            } = picked_data;
            *outline_width_px *= s;
            *point_radius_extra_px *= s;
            *contour_width_extra_px *= s;
        }

        // Annotation strokes, text and box padding are pixel dims; their
        // values and anchors are data or plot fractions and stay put.
        annotations.scale_in_place(s);

        // The gap between grouped bars is a pixel dim; the mode, the
        // direction and the group width (a fraction of the slot) are not.
        if let Some(crate::data_config::BarGroups {
            stack_order: _,
            mode: _,
            direction: _,
            group_width: _,
            bar_gap,
            // A switch, not a pixel dim.
            across_layers: _,
            // A value and a share of the slot, not pixel dims (#826).
            baseline: _,
            bar_gap_fraction: _,
        }) = bar_groups.as_mut()
        {
            *bar_gap *= s;
        }

        // The colourbar's axis goes through the same helper as the four chart
        // axes — a new pixel field on `AxisOptions` must not be scalable on the
        // chart axes and silently fixed on the colourbar's. `length_frac` is a
        // fraction of the data area and stays put.
        if let Some(bar) = colorbar.as_mut() {
            let ColorBarOptions {
                visible: _,
                side,
                thickness_px,
                gap_px,
                length_frac: _,
                align: _,
                offset_x,
                offset_y,
                colormap: _,
                nan_color: _,
                border_color: _,
                border_width,
                axis,
            } = bar;
            *thickness_px *= s;
            *gap_px *= s;
            *border_width *= s;
            *offset_x *= s;
            *offset_y *= s;
            scale_axis_in_place(axis, s);
            scale_label_gap(axis, side, false, s);
        }

        // Sketch wobble dims are pixel-based visual dims too. Scaled only in
        // Stylized modes — `Precise` carries no dims, so the precise path
        // sees no change. Milkyway must come out RESOLUTION-INVARIANT:
        // px-sized dims (ribbon width, spread, star size, structure
        // constants via structure_scale) multiply, and `star_density`
        // (stars per arc-PX) divides — the arc itself gains px with the
        // scale, so dividing keeps the star COUNT per data span identical.
        // Without the division a 2× export doubles the stars and the chains
        // bloat into overexposed blobs (field report).
        match draw_style {
            DrawStyle::Sketch(SketchOptions {
                amplitude_px,
                wavelength_px,
                seed: _,
            }) => {
                *amplitude_px *= s;
                *wavelength_px *= s;
            }
            DrawStyle::Milkyway(MilkywayOptions {
                star_density,
                ribbon_width_px,
                ribbon_intensity: _,
                star_scale,
                star_brightness: _,
                spread_px,
                structure_scale,
                faint_bias: _,
                glow: _,
                nebula: _,
                dust: _,
                planet_rim: _,
                seed: _,
            }) => {
                *ribbon_width_px *= s;
                *spread_px *= s;
                *star_scale *= s;
                *structure_scale *= s;
                if s > 0.0 {
                    *star_density /= s;
                }
            }
            DrawStyle::Constellation(ConstellationOptions {
                star_opacity: _,
                line_opacity: _,
            }) => {}
            DrawStyle::Precise => {}
        }
    }
}

/// Scale the pixel sizes of an axis' category text (#203): each rich tick
/// label's font size, and the group headers' font sizes and drag offset.
fn scale_category_text(axis: &mut AxisOptions, s: f32) {
    // Whole rich texts, segment size overrides included, as every other
    // rich text scales (`scale_rich_text`): a label whose segments state
    // their size is drawn at 2x as its 1x scaled.
    // The shared list is copied only when a category has rich text to
    // scale (#442): a plain categorical axis scales without touching it.
    if let Some(categories) = axis
        .categories
        .as_mut()
        .filter(|categories| categories.iter().any(|c| c.rich_label.is_some()))
    {
        for category in std::sync::Arc::make_mut(categories) {
            if let Some(rich) = &mut category.rich_label {
                scale_rich_text(rich, s);
            }
        }
    }
    if let Some(groups) = &mut axis.category_groups {
        for group in &mut groups.groups {
            scale_rich_text(&mut group.label, s);
        }
        groups.offset = [groups.offset[0] * s, groups.offset[1] * s];
    }
}

/// Scale one axis' pixel-based dims. Shared by the four chart axes and the
/// colourbar's z axis so the set of "which fields are pixels" is written once.
fn scale_axis_in_place(axis: &mut AxisOptions, s: f32) {
    let AxisOptions {
        scale: _,
        min: _,
        max: _,
        major_spacing: _,
        minor_count: _,
        inverted: _,
        label_style,
        tick: _,
        title_option,
        out_margin,
        line_offset,
        line_visible: _,
        line_color: _,
        line_width,
        line_style: _,
        major_tick_length,
        minor_tick_length,
        // Configuration, not pixels.
        // Category text sizes and the group headers' offset are pixels
        // (#203); scaled below.
        categories: _,
        category_groups: _,
        category_window: _,
        category_order: _,
        // A value of the perpendicular axis.
        cross_at: _,
        // A tick policy, not pixels.
        log_ticks: _,
        log_base: _,
        // The gap and the mark are in pixels (#249).
        breaks,
        // Shown units, not pixels.
        unit: _,
        // A colour and a pattern of categories, not pixels.
        category_bands: _,
        // Lengths in base pairs and a share of the axis, not pixels.
        genomic: _,
        // Values in data units; an own text's size is pixels, scaled
        // below.
        extra_ticks,
        // Placements, not pixels (#797).
        tick_place: _,
        label_place: _,
        title_place: _,
        crossing_label: _,
    } = axis;
    for tick in extra_ticks.iter_mut() {
        if let Some(text) = &mut tick.text {
            scale_rich_text(text, s);
        }
    }
    if let Some(AxisBreaks {
        ranges: _,
        style: _,
        gap_px,
        mark,
        frame_each_panel: _,
        // Shares of the axis length, not pixels.
        sizing: _,
    }) = breaks
    {
        *gap_px *= s;
        if let BreakMark::Slash {
            size,
            color: _,
            width,
        } = mark
        {
            *size *= s;
            *width *= s;
        }
    }
    let LabelStyle {
        visible: _,
        color: _,
        font_size,
        label_visible: _,
        label_font: _,
        label_offset_x,
        label_offset_y,
        format: _,
        significant_digits: _,
        clearance: _,
        angle_degrees: _,
    } = label_style;
    *font_size *= s;
    *label_offset_x *= s;
    *label_offset_y *= s;
    let AxisTitleOptions {
        text,
        visible: _,
        offset_x,
        offset_y,
        angle_degrees: _,
    } = title_option;
    scale_rich_text(text, s);
    *offset_x *= s;
    *offset_y *= s;
    *out_margin *= s;
    *line_offset *= s;
    *line_width *= s;
    *major_tick_length *= s;
    *minor_tick_length *= s;
    scale_category_text(axis, s);
}

/// Scale one legend's pixel-based dims: the parent's and every overlay's.
fn scale_legend_in_place(legend: &mut crate::legend::Legend, s: f32) {
    let crate::legend::Legend {
        visible: _,
        content,
        corner: _,
        offset_x,
        offset_y,
        padding,
        bg_color: _,
        border_color: _,
    } = legend;
    *offset_x *= s;
    *offset_y *= s;
    *padding *= s;
    scale_rich_text(content, s);
    scale_legend_inset(legend, s);
}

/// [`scale_legend_in_place`] for the size legend (#798). Its markers'
/// radii come from the series' size map in logical pixels and are drawn at
/// the scale the chrome is given, so nothing here holds them.
fn scale_size_legend_in_place(legend: &mut crate::size_legend::SizeLegend, s: f32) {
    let crate::size_legend::SizeLegend {
        visible: _,
        series_id: _,
        title,
        values: _,
        count: _,
        direction: _,
        corner,
        offset_x,
        offset_y,
        title_offset_x,
        title_offset_y,
        padding,
        bg_color: _,
        border_color: _,
        color: _,
        label_style,
    } = legend;
    *offset_x *= s;
    *offset_y *= s;
    *title_offset_x *= s;
    *title_offset_y *= s;
    *padding *= s;
    scale_rich_text(title, s);
    label_style.font_size *= s;
    label_style.label_offset_x *= s;
    label_style.label_offset_y *= s;
    let (dx, dy) = legend_inset_shift(*corner, s);
    *offset_x += dx;
    *offset_y += dy;
}

/// The tick-label gap ([`crate::layout::LABEL_GAP`]) is a fixed pixel
/// distance of the shared layout, not a config field, so scaling cannot
/// multiply it. A scaled config moves the labels outward by the extra
/// `(s − 1) × LABEL_GAP` through their offset instead, and lays them out
/// exactly as the 1x config scaled. Polar labels read the offset in their own
/// frame: outward along a spoke for the angle axis, towards the label side
/// of the ray for the radius axis.
fn scale_label_gap(axis: &mut AxisOptions, side: &Side, polar: bool, s: f32) {
    let extra = (s - 1.0) * crate::layout::LABEL_GAP;
    let ls = &mut axis.label_style;
    match side {
        _ if polar && matches!(side, Side::Bottom | Side::Left) => ls.label_offset_y += extra,
        Side::Top => ls.label_offset_y -= extra,
        Side::Bottom => ls.label_offset_y += extra,
        Side::Left => ls.label_offset_x -= extra,
        Side::Right => ls.label_offset_x += extra,
    }
}

/// The legend's inset from its data-area corner
/// ([`crate::layout::LEGEND_INSET`]) is a fixed pixel distance, so a scaled
/// config moves the legend away from its corner by the extra
/// `(s − 1) × LEGEND_INSET` through its offset, as [`scale_label_gap`] does
/// for tick labels.
fn scale_legend_inset(legend: &mut crate::legend::Legend, s: f32) {
    let (dx, dy) = legend_inset_shift(legend.corner, s);
    legend.offset_x += dx;
    legend.offset_y += dy;
}

/// The offset that makes up a legend box's fixed inset at scale `s`
/// ([`scale_legend_inset`]), away from its corner.
fn legend_inset_shift(corner: crate::legend::LegendCorner, s: f32) -> (f32, f32) {
    use crate::legend::LegendCorner;
    let extra = (s - 1.0) * crate::layout::LEGEND_INSET;
    let (sx, sy) = match corner {
        LegendCorner::TopLeft => (1.0, 1.0),
        LegendCorner::TopRight => (-1.0, 1.0),
        LegendCorner::BottomLeft => (1.0, -1.0),
        LegendCorner::BottomRight => (-1.0, -1.0),
    };
    (sx * extra, sy * extra)
}

impl Config {
    /// Multiply every text size of this chart by `s` (#292), reading each
    /// size from `stored` where it is given and from the chart itself where
    /// it is not: the chart title, each axis' tick labels, title, rich
    /// category labels and group headers (the four chart axes, every
    /// overlay's and the colourbar's) and each legend's content, whose
    /// symbols are sized in ems of it. Value labels take their axis' tick
    /// label size. Nothing else changes: bands, offsets, line widths and
    /// tick lengths stay.
    ///
    /// A subplot's resolved chart ([`Config::subplot_config`]) is scaled in
    /// place by its text scale. `stored` with `1.0` puts the stored sizes
    /// back into a chart resolved or edited from it before it is stored, so
    /// the factor is never written into the document.
    pub(crate) fn scale_text_sizes(&mut self, stored: Option<&Config>, s: f32) {
        rich_text_sizes(
            &mut self.chart_title.text,
            stored.map(|c| &c.chart_title.text),
            s,
        );
        axis_text_sizes(&mut self.top_x, stored.map(|c| &c.top_x), s);
        axis_text_sizes(&mut self.bottom_x, stored.map(|c| &c.bottom_x), s);
        axis_text_sizes(&mut self.left_y, stored.map(|c| &c.left_y), s);
        axis_text_sizes(&mut self.right_y, stored.map(|c| &c.right_y), s);
        rich_text_sizes(
            &mut self.legend.content,
            stored.map(|c| &c.legend.content),
            s,
        );
        for (index, overlay) in self.overlays.iter_mut().enumerate() {
            let from = stored.and_then(|c| c.overlays.get(index));
            axis_text_sizes(&mut overlay.y_axis, from.map(|o| &o.y_axis), s);
            axis_text_sizes(&mut overlay.x_axis, from.map(|o| &o.x_axis), s);
            if let Some(legend) = overlay.legend.as_mut() {
                let from = from.and_then(|o| o.legend.as_ref());
                rich_text_sizes(&mut legend.content, from.map(|l| &l.content), s);
            }
        }
        if let Some(bar) = self.colorbar.as_mut() {
            let from = stored.and_then(|c| c.colorbar.as_ref());
            axis_text_sizes(&mut bar.axis, from.map(|b| &b.axis), s);
        }
        if let Some(legend) = self.size_legend.as_mut() {
            let from = stored.and_then(|c| c.size_legend.as_ref());
            rich_text_sizes(&mut legend.title, from.map(|l| &l.title), s);
            legend.label_style.font_size =
                from.map_or(legend.label_style.font_size, |l| l.label_style.font_size) * s;
        }
    }
}

/// [`Config::scale_text_sizes`] for one axis.
fn axis_text_sizes(to: &mut AxisOptions, from: Option<&AxisOptions>, s: f32) {
    let stored = from.map_or(to.label_style.font_size, |a| a.label_style.font_size);
    to.label_style.font_size = stored * s;
    rich_text_sizes(
        &mut to.title_option.text,
        from.map(|a| &a.title_option.text),
        s,
    );
    let rich_categories = to
        .categories
        .as_mut()
        .filter(|categories| categories.iter().any(|c| c.rich_label.is_some()))
        .map(std::sync::Arc::make_mut);
    for (index, category) in rich_categories.into_iter().flatten().enumerate() {
        if let Some(rich) = category.rich_label.as_mut() {
            let from = from
                .and_then(|a| a.categories.as_ref()?.get(index))
                .and_then(|c| c.rich_label.as_ref());
            rich_text_sizes(rich, from, s);
        }
    }
    if let Some(groups) = to.category_groups.as_mut() {
        for (index, group) in groups.groups.iter_mut().enumerate() {
            let from = from.and_then(|a| a.category_groups.as_ref()?.groups.get(index));
            rich_text_sizes(&mut group.label, from.map(|g| &g.label), s);
        }
    }
}

/// [`Config::scale_text_sizes`] for one text: its size and every segment's
/// own size.
fn rich_text_sizes(to: &mut RichText, from: Option<&RichText>, s: f32) {
    to.font_size = from.map_or(to.font_size, |t| t.font_size) * s;
    for (index, segment) in to.segments.iter_mut().enumerate() {
        if let Some(size) = segment.font_size.as_mut() {
            let stored = from
                .and_then(|t| t.segments.get(index)?.font_size)
                .unwrap_or(*size);
            *size = stored * s;
        }
    }
}

/// Scale a `RichText`'s pixel-based dims: the document-level `font_size` and
/// every per-segment `font_size` override.
fn scale_rich_text(rt: &mut RichText, s: f32) {
    rt.font_size *= s;
    for seg in &mut rt.segments {
        if let Some(size) = seg.font_size.as_mut() {
            *size *= s;
        }
    }
}

// z -> colour normalization. This is the formula the CPU strip and the GPU field
// sampler share, so its edges are contracts, not incidental behaviour.
#[cfg(test)]
mod colorbar_normalization_tests {
    use crate::color::Color;
    use crate::colormap::ColorMap;
    use crate::config::AxisScale;

    #[test]
    fn a_linear_bar_normalizes_and_clamps() {
        let mut bar = crate::defaults::color_bar_options();
        bar.axis.min = -50.0;
        bar.axis.max = 150.0;

        assert_eq!(bar.normalized_z(-50.0), Some(0.0));
        assert_eq!(bar.normalized_z(150.0), Some(1.0));
        assert_eq!(bar.normalized_z(50.0), Some(0.5));
        // Outside the range is the endpoint colour, not an out-of-range index.
        assert_eq!(bar.normalized_z(-1000.0), Some(0.0));
        assert_eq!(bar.normalized_z(1000.0), Some(1.0));
    }

    #[test]
    fn a_logarithmic_bar_normalizes_in_decades_and_rejects_non_positive() {
        let mut bar = crate::defaults::color_bar_options();
        bar.axis.scale = AxisScale::Logarithmic;
        bar.axis.min = 1.0e-2;
        bar.axis.max = 1.0e2;

        assert_eq!(bar.normalized_z(1.0e-2), Some(0.0));
        assert_eq!(bar.normalized_z(1.0e2), Some(1.0));
        assert_eq!(bar.normalized_z(1.0), Some(0.5));

        // No logarithm to take. These are `nan_color`'s job — clamping them to
        // the low end would draw them as "smallest", which they are not.
        assert_eq!(bar.normalized_z(0.0), None);
        assert_eq!(bar.normalized_z(-1.0), None);
    }

    #[test]
    fn unplaceable_values_and_ranges_yield_none() {
        let mut bar = crate::defaults::color_bar_options();
        bar.axis.min = 0.0;
        bar.axis.max = 1.0;
        assert_eq!(bar.normalized_z(f64::NAN), None);
        assert_eq!(bar.normalized_z(f64::INFINITY), None);

        // A degenerate range has no ramp position for anything.
        bar.axis.max = bar.axis.min;
        assert_eq!(bar.normalized_z(0.0), None);

        bar.axis.max = f64::NAN;
        assert_eq!(bar.normalized_z(0.0), None);
    }

    #[test]
    fn color_for_z_falls_back_to_nan_color() {
        let mut bar = crate::defaults::color_bar_options();
        bar.axis.scale = AxisScale::Logarithmic;
        bar.axis.min = 1.0;
        bar.axis.max = 100.0;
        bar.colormap = ColorMap::GrayScale;
        bar.nan_color = Color::from_rgb8(255, 0, 255);

        assert_eq!(bar.color_for_z(1.0), ColorMap::GrayScale.sample(0.0));
        assert_eq!(bar.color_for_z(100.0), ColorMap::GrayScale.sample(1.0));
        assert_eq!(bar.color_for_z(0.0), bar.nan_color);
        assert_eq!(bar.color_for_z(f64::NAN), bar.nan_color);
    }

    // `inverted` is screen layout, not colour assignment.
    #[test]
    fn inverting_the_axis_does_not_reverse_the_ramp() {
        let mut bar = crate::defaults::color_bar_options();
        bar.axis.min = 0.0;
        bar.axis.max = 10.0;
        let upright = bar.normalized_z(2.5);
        bar.axis.inverted = true;
        assert_eq!(bar.normalized_z(2.5), upright);
    }
}

// High-DPI export invariance for the colourbar. `scaled(s)` must multiply every
// pixel dim it owns — including the ones inside its axis, which is why the axis
// scaling is a shared helper and not a loop over the four chart axes.
#[cfg(test)]
mod colorbar_scale_tests {

    #[test]
    fn scaling_a_config_scales_the_colorbar_pixels_but_not_its_fractions() {
        let mut cfg = crate::defaults::config();
        cfg.colorbar = Some(crate::defaults::color_bar_options());
        let before = cfg.colorbar.clone().expect("colourbar");

        let scaled = cfg.scaled(2.0);
        let after = scaled.colorbar.as_ref().expect("colourbar");

        assert_eq!(after.thickness_px, before.thickness_px * 2.0);
        assert_eq!(after.gap_px, before.gap_px * 2.0);
        assert_eq!(after.border_width, before.border_width * 2.0);
        assert_eq!(after.axis.out_margin, before.axis.out_margin * 2.0);
        assert_eq!(
            after.axis.major_tick_length,
            before.axis.major_tick_length * 2.0
        );
        assert_eq!(
            after.axis.minor_tick_length,
            before.axis.minor_tick_length * 2.0
        );
        assert_eq!(after.axis.line_width, before.axis.line_width * 2.0);
        assert_eq!(
            after.axis.label_style.font_size,
            before.axis.label_style.font_size * 2.0
        );

        // Fractions, ranges, and colours are not pixels.
        assert_eq!(after.length_frac, before.length_frac);
        assert_eq!(after.axis.min, before.axis.min);
        assert_eq!(after.axis.max, before.axis.max);
        assert_eq!(after.colormap, before.colormap);
        assert_eq!(after.nan_color, before.nan_color);
    }

    // The colourbar's axis must scale by exactly the same rule as a chart axis
    // on the same side: if the two ever diverge, a high-DPI export puts the
    // bar's labels at a different size or gap than the axis labels beside them.
    #[test]
    fn the_colorbar_axis_scales_like_a_chart_axis() {
        let mut cfg = crate::defaults::config();
        let mut bar = crate::defaults::color_bar_options();
        assert_eq!(bar.side, crate::layout::Side::Right);
        bar.axis = cfg.right_y.clone();
        cfg.colorbar = Some(bar);

        let scaled = cfg.scaled(1.75);
        assert_eq!(scaled.colorbar.expect("colourbar").axis, scaled.right_y);
    }

    // The fixed tick-label gap and legend inset are layout constants, not
    // fields, so a scaled config moves labels and legend by the extra gap and
    // lays them out as the 1x config scaled.
    #[test]
    fn scaling_keeps_the_fixed_label_gap_and_legend_inset_proportional() {
        use crate::layout::{LABEL_GAP, LEGEND_INSET};
        let cfg = crate::defaults::config();
        let scaled = cfg.scaled(2.0);
        for (before, after, outward) in [
            (&cfg.top_x, &scaled.top_x, (0.0, -1.0)),
            (&cfg.bottom_x, &scaled.bottom_x, (0.0, 1.0)),
            (&cfg.left_y, &scaled.left_y, (-1.0, 0.0)),
            (&cfg.right_y, &scaled.right_y, (1.0, 0.0)),
        ] {
            let ls = (&before.label_style, &after.label_style);
            assert_eq!(
                ls.1.label_offset_x,
                ls.0.label_offset_x * 2.0 + outward.0 * LABEL_GAP
            );
            assert_eq!(
                ls.1.label_offset_y,
                ls.0.label_offset_y * 2.0 + outward.1 * LABEL_GAP
            );
        }
        let (sx, sy) = match cfg.legend.corner {
            crate::legend::LegendCorner::TopLeft => (1.0, 1.0),
            crate::legend::LegendCorner::TopRight => (-1.0, 1.0),
            crate::legend::LegendCorner::BottomLeft => (1.0, -1.0),
            crate::legend::LegendCorner::BottomRight => (-1.0, -1.0),
        };
        assert_eq!(
            scaled.legend.offset_x,
            cfg.legend.offset_x * 2.0 + sx * LEGEND_INSET
        );
        assert_eq!(
            scaled.legend.offset_y,
            cfg.legend.offset_y * 2.0 + sy * LEGEND_INSET
        );
        // At 1x nothing moves.
        assert_eq!(cfg.scaled(1.0), cfg);
    }
}

#[cfg(test)]
mod category_text_scale_tests {
    use crate::color::Color;
    use crate::config::{Category, CategoryGroup, CategoryGroups};
    use crate::text::RichText;

    // A category label or group header whose segments state their size
    // (#357) scales with the rest of the text: 2x is 1x scaled.
    #[test]
    fn segment_sizes_of_category_text_scale() {
        let mut cfg = crate::defaults::config();
        let mut label = RichText::plain("4p", Color::BLACK, 24.0, "");
        for segment in &mut label.segments {
            segment.font_size = Some(20.0);
        }
        let mut category = Category::new("a", "4p");
        category.rich_label = Some(label.clone());
        cfg.bottom_x.categories = Some(vec![category, Category::new("b", "b")].into());
        cfg.bottom_x.category_groups = Some(CategoryGroups {
            groups: vec![CategoryGroup {
                label,
                first: "a".into(),
                last: "b".into(),
                bracket: true,
            }],
            offset: [0.0; 2],
        });
        let scaled = cfg.scaled(2.0);
        let rich = scaled.bottom_x.categories.as_ref().unwrap()[0]
            .rich_label
            .as_ref()
            .unwrap();
        let group = &scaled.bottom_x.category_groups.as_ref().unwrap().groups[0].label;
        for text in [rich, group] {
            assert_eq!(text.font_size, 48.0);
            assert!(text.segments.iter().all(|s| s.font_size == Some(40.0)));
        }
    }
}

// Legend types live in `crate::legend`; re-exported here so existing
// `config::Legend…` paths keep working.
pub use crate::legend::{
    Legend, LegendCorner, LegendEntryKind, LegendMismatch, LegendSymbolMismatch, LegendWarning,
    append_legend_entry, append_legend_entry_rich, legend_entry_count, legend_entry_of_series,
    legend_entry_series_id, legend_symbol_mismatches, remove_legend_entry, scatter_shape_char,
    series_legend_entry, series_symbol_segments, set_legend_entry_label, symbol_segments,
    update_legend_symbols_preserving_text,
};

// The wire form of `Config`: every field added after a release is additive
// schema, absent at its default so a document written before it parses and
// re-serializes byte-identically, and round-trips when set. `draw_style` is
// the pattern: `Precise` must not serialize, the enum is internally tagged
// (`"mode"`) so a style's parameters sit INLINE next to the tag — the same
// discipline as `RichSegment`'s per-segment overrides (text.rs).
//
// One test runs every check in turn (#47 §3): the renderer's
// `released_documents.rs` holds the fixture documents, so this module keeps
// the model's own coverage without a copy of them per field. Each check is a
// plain function so a failure names it.
#[cfg(all(test, feature = "serde"))]
mod serde_tests {
    use super::{Config, DataSelectionsConfig, DrawStyle, PickedDataRef, SketchOptions};

    /// Serialized default config — `draw_style` is `Precise`, so the JSON has
    /// no `"draw_style"` key: exactly the shape of pre-sketch documents.
    fn default_config_json() -> serde_json::Value {
        serde_json::to_value(crate::defaults::config()).expect("serialize Config")
    }

    // `line_offsets` is additive: absent at its default, so an older document
    // parses and re-serializes byte-identically; `step_x` is omitted at zero;
    // set, it round-trips, on the chart and on a subplot's chart.
    fn line_offsets_round_trip_and_old_documents_unchanged() {
        use crate::data_config::LineOffsets;
        let json = default_config_json();
        assert!(json.get("line_offsets").is_none(), "{json}");
        let text = serde_json::to_string(&crate::defaults::config()).unwrap();
        let old: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(old.line_offsets, None);
        assert_eq!(serde_json::to_string(&old).unwrap(), text);

        let mut cfg = crate::defaults::config();
        cfg.line_offsets = Some(LineOffsets {
            series: vec!["a".into(), "b".into()],
            step_y: 0.5,
            step_x: 0.0,
        });
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(
            json["line_offsets"],
            serde_json::json!({ "series": ["a", "b"], "step_y": 0.5 })
        );
        assert_eq!(serde_json::from_value::<Config>(json).unwrap(), cfg);
        cfg.line_offsets.as_mut().unwrap().step_x = -0.25;
        let mut subplot = crate::defaults::subplot();
        subplot.config.line_offsets = cfg.line_offsets.clone();
        cfg.subplots.push(subplot);
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["line_offsets"]["step_x"], serde_json::json!(-0.25));
        assert_eq!(
            json["subplots"][0]["config"]["line_offsets"],
            json["line_offsets"]
        );
        assert_eq!(serde_json::from_value::<Config>(json).unwrap(), cfg);
        // A partial group reads the missing keys as their defaults.
        let partial: LineOffsets = serde_json::from_str(r#"{"series":["a"]}"#).unwrap();
        assert_eq!(partial.step_y, 0.0);
        // A scaled export keeps the steps: they are data units.
        assert_eq!(cfg.scaled(2.0).line_offsets, cfg.line_offsets);
    }

    // The layer fields are additive schema in the same way: `active_layer`,
    // `annotations` and `overlays` are absent at their defaults (so every
    // document written before them is byte-identical), parse to the defaults
    // when missing, and round-trip when set. `active_layer` and `annotations`
    // also exist on the radial chart and the legacy documents.
    fn layer_fields_default_and_are_omitted_from_json() {
        use crate::LayerRef;
        let json = default_config_json();
        assert!(json.get("active_layer").is_none(), "{json}");
        assert!(json.get("annotations").is_none(), "{json}");
        assert!(json.get("overlays").is_none(), "{json}");
        let cfg: Config = serde_json::from_value(json).expect("pre-layer document parses");
        assert_eq!(cfg.active_layer, LayerRef::Base);
        assert_eq!(cfg.annotations, crate::defaults::annotation_layer());

        let mut cfg = crate::defaults::config();
        cfg.active_layer = LayerRef::Overlay(1);
        cfg.annotations.visible = false;
        cfg.overlays.push(crate::layer::OverlayLayer {
            series: vec!["b".into()],
            ..crate::defaults::overlay_layer()
        });
        cfg.overlays.push(crate::defaults::overlay_layer());
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["active_layer"], serde_json::json!({ "Overlay": 1 }));
        assert_eq!(json["annotations"], serde_json::json!({ "visible": false }));
        assert_eq!(json["overlays"].as_array().map(Vec::len), Some(2));
        assert_eq!(json["overlays"][0]["series"], serde_json::json!(["b"]));
        let back: Config = serde_json::from_value(json).unwrap();
        assert_eq!(back, cfg);

        for (name, json) in [
            (
                "radial",
                serde_json::to_value(crate::defaults::radial_chart()).unwrap(),
            ),
            (
                "categorical",
                serde_json::to_value(crate::defaults::categorical_chart()).unwrap(),
            ),
            (
                "boxplot",
                serde_json::to_value(crate::defaults::box_plot_chart()).unwrap(),
            ),
            (
                "radar",
                serde_json::to_value(crate::defaults::radar_chart()).unwrap(),
            ),
        ] {
            assert!(json.get("active_layer").is_none(), "{name}: {json}");
            assert!(json.get("annotations").is_none(), "{name}: {json}");
        }
        let mut radial = crate::defaults::radial_chart();
        radial.active_layer = LayerRef::Annotations;
        let json = serde_json::to_value(&radial).unwrap();
        assert_eq!(json["active_layer"], serde_json::json!("Annotations"));
        let back: crate::radial::RadialChart = serde_json::from_value(json).unwrap();
        assert_eq!(back, radial);
    }

    /// The default document is the shape of documents written before
    /// `draw_style` and `picked_data` existed: `Precise` is
    /// not serialized, and each missing key parses to its default.
    fn a_document_without_the_additive_keys_parses_to_their_defaults() {
        let json = default_config_json();
        assert!(
            json.get("draw_style").is_none(),
            "Precise draw_style must be skipped in serialization: {json}"
        );
        let cfg: Config = serde_json::from_value(json)
            .expect("pre-sketch, pre-picker and pre-data-pick document parses");
        assert_eq!(cfg.draw_style, DrawStyle::Precise);
        assert_eq!(cfg.picked_data, None);
    }

    fn sketch_tag_alone_yields_all_defaults() {
        let mut json = default_config_json();
        json.as_object_mut()
            .unwrap()
            .insert("draw_style".into(), serde_json::json!({ "mode": "sketch" }));
        let cfg: Config = serde_json::from_value(json).expect("tag-only sketch object parses");
        let s = *cfg.draw_style.sketch().expect("sketch enabled");
        assert_eq!(s, crate::defaults::sketch_options());
        // Pin the stock values themselves, not just Default == Default.
        assert_eq!(s.amplitude_px, 1.5);
        assert_eq!(s.wavelength_px, 60.0);
        assert_eq!(s.seed, 0);
    }

    fn partial_sketch_fields_fill_remaining_defaults() {
        let mut json = default_config_json();
        json.as_object_mut().unwrap().insert(
            "draw_style".into(),
            serde_json::json!({ "mode": "sketch", "seed": 7 }),
        );
        let cfg: Config = serde_json::from_value(json).expect("partial sketch object parses");
        assert_eq!(
            cfg.draw_style,
            DrawStyle::Sketch(SketchOptions {
                seed: 7,
                ..crate::defaults::sketch_options()
            })
        );
    }

    fn sketch_round_trips_with_inline_fields() {
        let mut cfg = crate::defaults::config();
        cfg.draw_style = DrawStyle::Sketch(SketchOptions {
            amplitude_px: 2.5,
            wavelength_px: 42.0,
            seed: 9,
        });
        let json = serde_json::to_value(&cfg).expect("serialize Config");
        // Internally tagged: the SketchOptions fields are inline siblings of
        // `"mode"`, not a nested object.
        let ds = json.get("draw_style").expect("draw_style key present");
        assert_eq!(ds.get("mode"), Some(&serde_json::json!("sketch")));
        assert_eq!(ds.get("amplitude_px"), Some(&serde_json::json!(2.5)));
        assert_eq!(ds.get("wavelength_px"), Some(&serde_json::json!(42.0)));
        assert_eq!(ds.get("seed"), Some(&serde_json::json!(9)));
        let back: Config = serde_json::from_value(json).expect("round-trip parses");
        assert_eq!(back.draw_style, cfg.draw_style);
    }

    fn explicit_precise_mode_deserializes_to_precise() {
        let mut json = default_config_json();
        json.as_object_mut().unwrap().insert(
            "draw_style".into(),
            serde_json::json!({ "mode": "precise" }),
        );
        let cfg: Config = serde_json::from_value(json).expect("explicit precise parses");
        assert_eq!(cfg.draw_style, DrawStyle::Precise);
    }

    fn legacy_picked_points_empty_object_yields_the_default_selection() {
        let mut json = default_config_json();
        json.as_object_mut()
            .unwrap()
            .insert("picked_points".into(), serde_json::json!({}));
        let cfg: Config = serde_json::from_value(json).expect("tag-only picked_points parses");
        assert_eq!(
            cfg.picked_data,
            Some(crate::defaults::data_selections_config())
        );
        let written = serde_json::to_value(&cfg).unwrap();
        assert!(written.get("picked_points").is_none(), "{written}");
    }

    /// A document written before 0.19 with only `picked_points`: its points
    /// become point refs drawn in its ring's look.
    fn legacy_picked_points_alone_become_the_selection() {
        let mut json = default_config_json();
        json.as_object_mut().unwrap().insert(
            "picked_points".into(),
            serde_json::json!({
                "visible": false,
                "refs": [
                    {"series_id": "series-a", "point_index": 2},
                    {"source_id": "source-a", "series_id": "series-b", "point_index": 4}
                ],
                "ring_color": {"r": 0.0, "g": 1.0, "b": 0.0, "a": 1.0},
                "ring_width_px": 3.0,
                "radius_extra_px": 2.5
            }),
        );
        let cfg: Config = serde_json::from_value(json).expect("legacy picks parse");
        assert_eq!(
            cfg.picked_data,
            Some(DataSelectionsConfig {
                visible: false,
                refs: vec![
                    PickedDataRef::Point {
                        source_id: None,
                        series_id: "series-a".into(),
                        point_index: 2,
                    },
                    PickedDataRef::Point {
                        source_id: Some("source-a".into()),
                        series_id: "series-b".into(),
                        point_index: 4,
                    },
                ],
                highlight_color: crate::color::Color::from_rgba(0.0, 1.0, 0.0, 1.0),
                outline_width_px: 3.0,
                point_radius_extra_px: 2.5,
                ..crate::defaults::data_selections_config()
            })
        );
    }

    /// Beside `picked_data`, the shown legacy points join its refs in its
    /// look; hidden ones are left out.
    fn legacy_picked_points_join_picked_data() {
        let legacy = |visible: bool| {
            let mut json = default_config_json();
            let object = json.as_object_mut().unwrap();
            object.insert(
                "picked_points".into(),
                serde_json::json!({
                    "visible": visible,
                    "refs": [{"series_id": "line", "point_index": 4}],
                    "ring_width_px": 9.0
                }),
            );
            object.insert(
                "picked_data".into(),
                serde_json::json!({
                    "refs": [{"kind": "histogram_bin", "series_id": "hist", "bin_index": 2}]
                }),
            );
            serde_json::from_value::<Config>(json)
                .expect("both selections parse")
                .picked_data
                .expect("one selection")
        };
        let shown = legacy(true);
        assert_eq!(shown.outline_width_px, 2.0, "picked_data keeps its look");
        assert_eq!(
            shown.refs,
            vec![
                PickedDataRef::HistogramBin {
                    source_id: None,
                    series_id: "hist".into(),
                    bin_index: 2,
                    half: None,
                },
                PickedDataRef::Point {
                    source_id: None,
                    series_id: "line".into(),
                    point_index: 4,
                },
            ]
        );
        assert_eq!(legacy(false).refs.len(), 1);
    }

    #[test]
    fn scale_scales_picked_data_pixel_dimensions() {
        let mut cfg = crate::defaults::config();
        cfg.picked_data = Some(crate::defaults::data_selections_config());
        cfg.scale_in_place(2.0);
        let picked = cfg.picked_data.expect("picked data");
        assert_eq!(picked.outline_width_px, 4.0);
        assert_eq!(picked.point_radius_extra_px, 6.0);
        assert_eq!(picked.contour_width_extra_px, 4.0);
    }

    fn picked_data_empty_object_yields_defaults() {
        let mut json = default_config_json();
        json.as_object_mut()
            .unwrap()
            .insert("picked_data".into(), serde_json::json!({}));
        let cfg: Config = serde_json::from_value(json).expect("empty picked_data parses");
        assert_eq!(
            cfg.picked_data,
            Some(crate::defaults::data_selections_config())
        );
    }

    fn typed_picked_data_round_trips_with_minimal_provenance() {
        let mut cfg = crate::defaults::config();
        cfg.picked_data = Some(DataSelectionsConfig {
            refs: vec![
                PickedDataRef::Point {
                    source_id: None,
                    series_id: "points".into(),
                    point_index: 3,
                },
                PickedDataRef::HistogramBin {
                    source_id: Some("source-a".into()),
                    series_id: "hist".into(),
                    bin_index: 4,
                    half: None,
                },
                PickedDataRef::MatrixCell {
                    source_id: None,
                    series_id: "heat".into(),
                    x_index: 5,
                    y_index: 6,
                },
                PickedDataRef::ContourLevel {
                    source_id: None,
                    series_id: "contour".into(),
                    level_index: 2,
                    x_index: 7,
                    y_index: 8,
                },
            ],
            ..crate::defaults::data_selections_config()
        });

        let json = serde_json::to_value(&cfg).expect("serialize typed selections");
        assert_eq!(json["picked_data"]["refs"][0]["kind"], "point");
        assert!(json["picked_data"]["refs"][0].get("source_id").is_none());
        assert_eq!(json["picked_data"]["refs"][1]["kind"], "histogram_bin");
        assert_eq!(json["picked_data"]["refs"][2]["kind"], "matrix_cell");
        assert_eq!(json["picked_data"]["refs"][3]["kind"], "contour_level");
        let back: Config = serde_json::from_value(json).expect("parse typed selections");
        assert_eq!(back.picked_data, cfg.picked_data);
    }

    fn constellation_tag_alone_yields_all_defaults() {
        let mut json = default_config_json();
        json["draw_style"] = serde_json::json!({ "mode": "constellation" });
        let cfg: Config = serde_json::from_value(json).expect("tag-only constellation parses");
        assert_eq!(
            cfg.draw_style,
            super::DrawStyle::Constellation(crate::defaults::constellation_options()),
        );
    }

    fn milkyway_tag_alone_yields_all_defaults() {
        let mut json = default_config_json();
        json["draw_style"] = serde_json::json!({ "mode": "milkyway" });
        let cfg: Config = serde_json::from_value(json).expect("tag-only milkyway parses");
        assert_eq!(
            cfg.draw_style,
            super::DrawStyle::Milkyway(crate::defaults::milkyway_options()),
        );
    }

    /// PARAM_SPECS defaults are literals (const context) — pin them to the
    /// `Default` impls so the two sources cannot drift, and pin every spec
    /// key to a real serde field by writing it through `draw_style` JSON.
    fn param_specs_match_defaults_and_serde_fields() {
        use super::{ConstellationOptions, MilkywayOptions, SketchOptions};

        let check = |mode: &str, specs: &[super::StyleParamSpec], defaults: serde_json::Value| {
            for s in specs {
                let d = defaults
                    .get(s.key)
                    .unwrap_or_else(|| panic!("{mode}: spec key {} is not a serde field", s.key))
                    .as_f64()
                    .expect("numeric field");
                assert!(
                    (d - s.default).abs() < 1e-6,
                    "{mode}.{}: spec default {} != Default impl {}",
                    s.key,
                    s.default,
                    d
                );
                assert!(
                    s.min <= s.default && s.default <= s.max,
                    "{mode}.{}: default outside range",
                    s.key
                );

                // Round-trip the key through the tagged enum to prove it is
                // accepted (a typo'd key would be silently ignored). Integer
                // specs must be written as JSON integers — u32 fields reject
                // a float literal.
                let mut style = serde_json::json!({ "mode": mode });
                style[s.key] = if s.integer {
                    serde_json::json!(s.max as i64)
                } else {
                    serde_json::json!(s.max)
                };
                let parsed: super::DrawStyle =
                    serde_json::from_value(style).expect("spec key parses in draw_style");
                let back = serde_json::to_value(parsed).expect("serialize");
                let v = back
                    .get(s.key)
                    .expect("key survives round trip")
                    .as_f64()
                    .unwrap();
                assert!(
                    (v - s.max).abs() < 1e-4,
                    "{mode}.{}: value did not stick",
                    s.key
                );
            }
        };

        check(
            "sketch",
            SketchOptions::PARAM_SPECS,
            serde_json::to_value(crate::defaults::sketch_options()).unwrap(),
        );
        check(
            "milkyway",
            MilkywayOptions::PARAM_SPECS,
            serde_json::to_value(crate::defaults::milkyway_options()).unwrap(),
        );
        check(
            "constellation",
            ConstellationOptions::PARAM_SPECS,
            serde_json::to_value(crate::defaults::constellation_options()).unwrap(),
        );
        assert_eq!(super::DrawStyle::param_specs_for_mode("nope"), None);
        assert_eq!(
            super::DrawStyle::param_specs_for_mode("precise"),
            Some(&[][..])
        );
    }

    fn constellation_round_trips_with_inline_fields() {
        let mut cfg = crate::defaults::config();
        cfg.draw_style = super::DrawStyle::Constellation(super::ConstellationOptions {
            star_opacity: 0.75,
            line_opacity: 0.25,
        });
        let json = serde_json::to_value(&cfg).expect("serialize");
        assert_eq!(json["draw_style"]["mode"], "constellation");
        assert_eq!(json["draw_style"]["star_opacity"], 0.75);
        assert_eq!(json["draw_style"]["line_opacity"], 0.25);
        let back: Config = serde_json::from_value(json).expect("parse back");
        assert_eq!(back.draw_style, cfg.draw_style);
    }

    fn milkyway_round_trips_with_inline_fields() {
        let mut cfg = crate::defaults::config();
        cfg.draw_style = super::DrawStyle::Milkyway(super::MilkywayOptions {
            star_density: 22.0,
            ribbon_width_px: 20.0,
            ribbon_intensity: 0.4,
            star_scale: 1.3,
            star_brightness: 1.8,
            spread_px: 3.5,
            structure_scale: 1.25,
            faint_bias: 4.5,
            glow: 0.8,
            nebula: 0.7,
            dust: 1.5,
            planet_rim: 0.5,
            seed: 9,
        });
        let json = serde_json::to_value(&cfg).expect("serialize");
        assert_eq!(json["draw_style"]["mode"], "milkyway");
        assert_eq!(json["draw_style"]["star_density"], 22.0);
        let back: Config = serde_json::from_value(json).expect("parse back");
        assert_eq!(back.draw_style, cfg.draw_style);
    }

    /// The one serde test of this file: the additive keys of `Config` and its
    /// draw styles, selections and categorical axes, in turn.
    #[test]
    fn serde_round_trips_the_additive_keys_and_parses_old_documents() {
        line_offsets_round_trip_and_old_documents_unchanged();
        layer_fields_default_and_are_omitted_from_json();
        a_document_without_the_additive_keys_parses_to_their_defaults();
        sketch_tag_alone_yields_all_defaults();
        partial_sketch_fields_fill_remaining_defaults();
        sketch_round_trips_with_inline_fields();
        explicit_precise_mode_deserializes_to_precise();
        legacy_picked_points_empty_object_yields_the_default_selection();
        legacy_picked_points_alone_become_the_selection();
        legacy_picked_points_join_picked_data();
        picked_data_empty_object_yields_defaults();
        typed_picked_data_round_trips_with_minimal_provenance();
        constellation_tag_alone_yields_all_defaults();
        milkyway_tag_alone_yields_all_defaults();
        param_specs_match_defaults_and_serde_fields();
        constellation_round_trips_with_inline_fields();
        milkyway_round_trips_with_inline_fields();
        super::category_axis_tests::categories_are_additive_on_the_wire();
        super::category_axis_tests::a_cuts_minor_count_is_additive_on_the_wire();
    }
}

//! Themes (#265, #291, #295): looks written into the document once.
//!
//! A theme family ([`ThemeFamily`]: `gallery`, `cool-slate`, `midnight`,
//! `warm-paper`, `dashboard`, `dashboard-dark`) is the way to theme a chart by name: it has a member
//! [`Theme`] for every [`ChartKind`] and a member [`RadialTheme`], and
//! [`Theme::apply_named`] gives each chart in scope its own kind's member,
//! so one name themes any chart. Any other look is a custom theme: a
//! [`Theme`] value, made for one kind (a family's member to start from,
//! [`ThemeFamily::theme`], with any field changed), applied with
//! [`Theme::apply`] or [`Theme::apply_to_its_kind`]; a chart of another
//! kind refuses it ([`ThemeError::WrongKind`]).
//!
//! A theme is a value, not a name stored in the document: applying one
//! writes exactly the fields it owns and keeps everything the user set as
//! content or layout. A theme owns:
//! - the chrome ([`ChromeTheme`]): the chart and plot fills, the draw style,
//!   the axis frame, the text look, the grid, the legend box and the
//!   selection highlight;
//! - one part per series family ([`SeriesTheme`]): colours through a
//!   palette, stroke widths, marker sizes and each family's materials.
//!
//! It keeps axis ranges, scales, tick spacing, label formats, categories,
//! axis breaks, the chart area, every offset, all text content, the
//! annotation layer, the overlay and subplot structure, series ids, columns
//! and labels, and the selection itself (only its highlight look changes).
//! Overlays take the theme with their chart; subplots take it as
//! [`ThemeScope`] chooses.
//!
//! Font sizes change what the margins must hold. The renderer's
//! `Chart::apply_theme` and `Chart::apply_custom_theme` refit the layout
//! after applying; a host that applies a theme to a bare [`Config`] calls
//! `layout::auto_layout` itself.

use crate::annotation::AnnotationKind;
use crate::color::Color;
use crate::colormap::ColorMap;
use crate::config::{
    AxisOptions, Config, DataSelectionsConfig, DrawStyle, GridOptions, TickVisibility,
};
use crate::data_config::{
    BoxPlotOverride, BoxPlotTarget, BoxPoints, BoxSeries, CategoryBarDirection,
    CategoryBarOverride, CategoryBarSeries, CategoryBarTarget, DataRenderType, FieldSeries,
    HistogramSeries, ParallelSeries, RadarPolygonSeries, RangeBarSeries, RangeColor, SeriesConfig,
    TernarySeries, VectorSeries, Violin, ViolinBody, ViolinHalf,
};
use crate::feynman::{ParticleLine, Wiggle};
use crate::layer::LayerRef;
use crate::legend::Legend;
use crate::line::LineStylePreset;
use crate::material::Material;
use crate::preset::{AxisPreset, ColorCycle};

mod catalog;
mod family;
mod kind;
use crate::radial::{RadialChart, RadialOutline, RadialSlice};
use crate::text::RichText;
pub use family::ThemeFamily;
pub use kind::ChartKind;

/// A chart look made for one kind of chart: the chrome and one part per
/// series family. Every built-in theme defines every part; a host edits any
/// field before applying.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct Theme {
    /// The kind of chart the theme is made for; [`Theme::apply`] refuses
    /// a chart of another kind.
    pub kind: ChartKind,
    pub chrome: ChromeTheme,
    pub series: SeriesTheme,
}

impl Theme {
    /// The documented default look, as `Theme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::kind`], for chained construction.
    pub fn with_kind(mut self, kind: ChartKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets [`Self::chrome`], for chained construction.
    pub fn with_chrome(mut self, chrome: ChromeTheme) -> Self {
        self.chrome = chrome;
        self
    }

    /// Sets [`Self::series`], for chained construction.
    pub fn with_series(mut self, series: SeriesTheme) -> Self {
        self.series = series;
        self
    }
}

/// The look of everything around the data.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct ChromeTheme {
    /// [`Config::background`]: the chart area's fill, or none.
    pub background: Option<Color>,
    /// [`Config::plot_background`]: the data area's fill, or none.
    pub plot_background: Option<Color>,
    pub draw_style: DrawStyle,
    /// The axis frame: which lines, ticks and tick labels are drawn. A
    /// family with a frame of its own replaces it
    /// ([`EnergyLevelTheme::axis_preset`], [`FeynmanTheme::axis_preset`]).
    pub axis_preset: AxisPreset,
    /// Whether the frame's ticks are drawn. `false` hides the ticks of
    /// every side the frame gives some and keeps their length, so the tick
    /// labels sit where they would beside drawn ticks.
    pub ticks: bool,
    /// The chart title and the axis titles.
    pub ink: Color,
    /// Axis lines and ticks.
    pub frame_ink: Color,
    /// Tick labels and the legend text.
    pub label_ink: Color,
    /// The legend text, where it differs from the tick labels; `None` is
    /// [`Self::label_ink`].
    pub legend_ink: Option<Color>,
    pub axis_width: f32,
    pub major_tick_length: f32,
    pub minor_tick_length: f32,
    /// The font family of every chrome text; empty is the default face.
    /// A [`Self::typeface`] replaces it for the texts it names.
    pub font: String,
    /// One family per text role (#527), replacing [`Self::font`]: the
    /// titles, the headings, the other texts and the tick labels each take
    /// their own family. `None` draws every chrome text in [`Self::font`].
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub typeface: Option<Typeface>,
    pub title_size: f32,
    pub axis_title_size: f32,
    pub tick_label_size: f32,
    pub legend_size: f32,
    pub grid: GridTheme,
    pub legend_fill: Color,
    pub legend_border: Color,
    /// The space between the legend box and its text, logical pixels.
    pub legend_padding: f32,
    pub colorbar: ColorBarTheme,
    pub highlight: HighlightTheme,
}

impl ChromeTheme {
    /// The documented default look, as `ChromeTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, background: Option<Color>) -> Self {
        self.background = background;
        self
    }

    /// Sets [`Self::plot_background`], for chained construction.
    pub fn with_plot_background(mut self, plot_background: Option<Color>) -> Self {
        self.plot_background = plot_background;
        self
    }

    /// Sets [`Self::draw_style`], for chained construction.
    pub fn with_draw_style(mut self, draw_style: DrawStyle) -> Self {
        self.draw_style = draw_style;
        self
    }

    /// Sets [`Self::axis_preset`], for chained construction.
    pub fn with_axis_preset(mut self, axis_preset: AxisPreset) -> Self {
        self.axis_preset = axis_preset;
        self
    }

    /// Sets [`Self::ticks`], for chained construction.
    pub fn with_ticks(mut self, ticks: bool) -> Self {
        self.ticks = ticks;
        self
    }

    /// Sets [`Self::ink`], for chained construction.
    pub fn with_ink(mut self, ink: Color) -> Self {
        self.ink = ink;
        self
    }

    /// Sets [`Self::frame_ink`], for chained construction.
    pub fn with_frame_ink(mut self, frame_ink: Color) -> Self {
        self.frame_ink = frame_ink;
        self
    }

    /// Sets [`Self::label_ink`], for chained construction.
    pub fn with_label_ink(mut self, label_ink: Color) -> Self {
        self.label_ink = label_ink;
        self
    }

    /// Sets [`Self::legend_ink`], for chained construction.
    pub fn with_legend_ink(mut self, legend_ink: Option<Color>) -> Self {
        self.legend_ink = legend_ink;
        self
    }

    /// Sets [`Self::axis_width`], for chained construction.
    pub fn with_axis_width(mut self, axis_width: f32) -> Self {
        self.axis_width = axis_width;
        self
    }

    /// Sets [`Self::major_tick_length`], for chained construction.
    pub fn with_major_tick_length(mut self, major_tick_length: f32) -> Self {
        self.major_tick_length = major_tick_length;
        self
    }

    /// Sets [`Self::minor_tick_length`], for chained construction.
    pub fn with_minor_tick_length(mut self, minor_tick_length: f32) -> Self {
        self.minor_tick_length = minor_tick_length;
        self
    }

    /// Sets [`Self::font`], for chained construction.
    pub fn with_font(mut self, font: String) -> Self {
        self.font = font;
        self
    }

    /// Sets [`Self::typeface`], for chained construction.
    pub fn with_typeface(mut self, typeface: Option<Typeface>) -> Self {
        self.typeface = typeface;
        self
    }

    /// Sets [`Self::title_size`], for chained construction.
    pub fn with_title_size(mut self, title_size: f32) -> Self {
        self.title_size = title_size;
        self
    }

    /// Sets [`Self::axis_title_size`], for chained construction.
    pub fn with_axis_title_size(mut self, axis_title_size: f32) -> Self {
        self.axis_title_size = axis_title_size;
        self
    }

    /// Sets [`Self::tick_label_size`], for chained construction.
    pub fn with_tick_label_size(mut self, tick_label_size: f32) -> Self {
        self.tick_label_size = tick_label_size;
        self
    }

    /// Sets [`Self::legend_size`], for chained construction.
    pub fn with_legend_size(mut self, legend_size: f32) -> Self {
        self.legend_size = legend_size;
        self
    }

    /// Sets [`Self::grid`], for chained construction.
    pub fn with_grid(mut self, grid: GridTheme) -> Self {
        self.grid = grid;
        self
    }

    /// Sets [`Self::legend_fill`], for chained construction.
    pub fn with_legend_fill(mut self, legend_fill: Color) -> Self {
        self.legend_fill = legend_fill;
        self
    }

    /// Sets [`Self::legend_border`], for chained construction.
    pub fn with_legend_border(mut self, legend_border: Color) -> Self {
        self.legend_border = legend_border;
        self
    }

    /// Sets [`Self::legend_padding`], for chained construction.
    pub fn with_legend_padding(mut self, legend_padding: f32) -> Self {
        self.legend_padding = legend_padding;
        self
    }

    /// Sets [`Self::colorbar`], for chained construction.
    pub fn with_colorbar(mut self, colorbar: ColorBarTheme) -> Self {
        self.colorbar = colorbar;
        self
    }

    /// Sets [`Self::highlight`], for chained construction.
    pub fn with_highlight(mut self, highlight: HighlightTheme) -> Self {
        self.highlight = highlight;
        self
    }
}

/// The font families a theme gives each role of its chrome texts (#527),
/// as `RichText.font` names them: a family the renderer cannot resolve
/// falls back like any unknown family. A segment set in bold takes the
/// family's bold face.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct Typeface {
    /// The chart title and every subplot's (panel's) title.
    pub title: String,
    /// The headings inside a chart: an energy-level chart's term columns
    /// and group headers.
    pub heading: String,
    /// Axis titles, the colourbar's title and the legend entries.
    pub text: String,
    /// Axis and colourbar tick labels.
    pub tick_labels: String,
}

impl Typeface {
    /// Every role in the default face, as `Typeface::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Figgy Dashboard Sans (#527), the face of the
    /// [`ThemeFamily::Dashboard`] and [`ThemeFamily::DashboardDark`]
    /// families: SemiBold titles, Medium headings
    /// and Regular for the other texts and the tick labels. The renderer
    /// bundles it behind its `font-dashboard` Cargo feature; without it the
    /// families fall back to the default face unless a host registers the
    /// font files.
    pub fn dashboard_sans() -> Self {
        Self {
            title: Self::DASHBOARD_SANS_SEMIBOLD.to_owned(),
            heading: Self::DASHBOARD_SANS_MEDIUM.to_owned(),
            text: Self::DASHBOARD_SANS.to_owned(),
            tick_labels: Self::DASHBOARD_SANS.to_owned(),
        }
    }

    /// The family name of Figgy Dashboard Sans Regular, and Bold for a
    /// bold segment.
    pub const DASHBOARD_SANS: &'static str = "Figgy Dashboard Sans";
    /// The family name of Figgy Dashboard Sans Medium.
    pub const DASHBOARD_SANS_MEDIUM: &'static str = "Figgy Dashboard Sans Medium";
    /// The family name of Figgy Dashboard Sans SemiBold.
    pub const DASHBOARD_SANS_SEMIBOLD: &'static str = "Figgy Dashboard Sans SemiBold";

    /// Sets [`Self::title`], for chained construction.
    pub fn with_title(mut self, title: String) -> Self {
        self.title = title;
        self
    }

    /// Sets [`Self::heading`], for chained construction.
    pub fn with_heading(mut self, heading: String) -> Self {
        self.heading = heading;
        self
    }

    /// Sets [`Self::text`], for chained construction.
    pub fn with_text(mut self, text: String) -> Self {
        self.text = text;
        self
    }

    /// Sets [`Self::tick_labels`], for chained construction.
    pub fn with_tick_labels(mut self, tick_labels: String) -> Self {
        self.tick_labels = tick_labels;
        self
    }
}

/// The colourbar's look; its map is the field part's
/// ([`FieldTheme::colormap`]). Its side, alignment, range and offsets stay.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct ColorBarTheme {
    pub border: Color,
    pub border_width: f32,
    /// The bar's thickness, logical pixels.
    pub thickness: f32,
    /// The bar's length as a share of the plot's side.
    pub length: f32,
    /// The gap between the plot and the bar, logical pixels.
    pub gap: f32,
    pub ticks: TickVisibility,
    /// The size of the bar's tick labels, in the chrome's label ink.
    pub label_size: f32,
    /// The size of the bar's title, in the chrome's ink.
    pub title_size: f32,
}

/// The former spelling of [`ColorBarTheme`], kept for one release (#496).
#[deprecated(note = "renamed to `ColorBarTheme`")]
pub type ColorbarTheme = ColorBarTheme;

impl ColorBarTheme {
    /// The documented default look, as `ColorBarTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::border`], for chained construction.
    pub fn with_border(mut self, border: Color) -> Self {
        self.border = border;
        self
    }

    /// Sets [`Self::border_width`], for chained construction.
    pub fn with_border_width(mut self, border_width: f32) -> Self {
        self.border_width = border_width;
        self
    }

    /// Sets [`Self::thickness`], for chained construction.
    pub fn with_thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness;
        self
    }

    /// Sets [`Self::length`], for chained construction.
    pub fn with_length(mut self, length: f32) -> Self {
        self.length = length;
        self
    }

    /// Sets [`Self::gap`], for chained construction.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Sets [`Self::ticks`], for chained construction.
    pub fn with_ticks(mut self, ticks: TickVisibility) -> Self {
        self.ticks = ticks;
        self
    }

    /// Sets [`Self::label_size`], for chained construction.
    pub fn with_label_size(mut self, label_size: f32) -> Self {
        self.label_size = label_size;
        self
    }

    /// Sets [`Self::title_size`], for chained construction.
    pub fn with_title_size(mut self, title_size: f32) -> Self {
        self.title_size = title_size;
        self
    }
}

/// One kind of grid line: whether it is drawn and how.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct GridLine {
    pub show: bool,
    pub color: Color,
    pub width: f32,
    pub style: LineStylePreset,
}

impl GridLine {
    /// The documented default look, as `GridLine::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::show`], for chained construction.
    pub fn with_show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::style`], for chained construction.
    pub fn with_style(mut self, style: LineStylePreset) -> Self {
        self.style = style;
        self
    }
}

/// The four kinds of grid line.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct GridTheme {
    pub major_x: GridLine,
    pub major_y: GridLine,
    pub minor_x: GridLine,
    pub minor_y: GridLine,
}

impl GridTheme {
    /// The documented default look, as `GridTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::major_x`], for chained construction.
    pub fn with_major_x(mut self, major_x: GridLine) -> Self {
        self.major_x = major_x;
        self
    }

    /// Sets [`Self::major_y`], for chained construction.
    pub fn with_major_y(mut self, major_y: GridLine) -> Self {
        self.major_y = major_y;
        self
    }

    /// Sets [`Self::minor_x`], for chained construction.
    pub fn with_minor_x(mut self, minor_x: GridLine) -> Self {
        self.minor_x = minor_x;
        self
    }

    /// Sets [`Self::minor_y`], for chained construction.
    pub fn with_minor_y(mut self, minor_y: GridLine) -> Self {
        self.minor_y = minor_y;
        self
    }
}

/// The selection highlight's look ([`DataSelectionsConfig`]); the selected
/// refs and their visibility stay.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct HighlightTheme {
    pub color: Color,
    pub outline_width_px: f32,
    pub point_radius_extra_px: f32,
    pub contour_width_extra_px: f32,
}

impl HighlightTheme {
    /// The documented default look, as `HighlightTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::outline_width_px`], for chained construction.
    pub fn with_outline_width_px(mut self, outline_width_px: f32) -> Self {
        self.outline_width_px = outline_width_px;
        self
    }

    /// Sets [`Self::point_radius_extra_px`], for chained construction.
    pub fn with_point_radius_extra_px(mut self, point_radius_extra_px: f32) -> Self {
        self.point_radius_extra_px = point_radius_extra_px;
        self
    }

    /// Sets [`Self::contour_width_extra_px`], for chained construction.
    pub fn with_contour_width_extra_px(mut self, contour_width_extra_px: f32) -> Self {
        self.contour_width_extra_px = contour_width_extra_px;
        self
    }
}

/// One part per series family.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct SeriesTheme {
    /// Series `i` takes `palette[i % palette.len()]`, on every part a
    /// palette colours ([`ColorCycle::apply_to_series`] names them). Empty
    /// keeps every series colour.
    pub palette: Vec<Color>,
    pub lines: LineTheme,
    pub bars: BarTheme,
    pub boxes: BoxTheme,
    pub fields: FieldTheme,
    pub vectors: VectorTheme,
    pub radar: RadarTheme,
    pub range_bars: RangeBarTheme,
    pub ternary: TernaryTheme,
    pub parallel: ParallelTheme,
    pub surfaces: SurfaceTheme,
    pub energy_levels: EnergyLevelTheme,
    pub feynman: FeynmanTheme,
}

impl SeriesTheme {
    /// The documented default look, as `SeriesTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::palette`], for chained construction.
    pub fn with_palette(mut self, palette: Vec<Color>) -> Self {
        self.palette = palette;
        self
    }

    /// Sets [`Self::lines`], for chained construction.
    pub fn with_lines(mut self, lines: LineTheme) -> Self {
        self.lines = lines;
        self
    }

    /// Sets [`Self::bars`], for chained construction.
    pub fn with_bars(mut self, bars: BarTheme) -> Self {
        self.bars = bars;
        self
    }

    /// Sets [`Self::boxes`], for chained construction.
    pub fn with_boxes(mut self, boxes: BoxTheme) -> Self {
        self.boxes = boxes;
        self
    }

    /// Sets [`Self::fields`], for chained construction.
    pub fn with_fields(mut self, fields: FieldTheme) -> Self {
        self.fields = fields;
        self
    }

    /// Sets [`Self::vectors`], for chained construction.
    pub fn with_vectors(mut self, vectors: VectorTheme) -> Self {
        self.vectors = vectors;
        self
    }

    /// Sets [`Self::radar`], for chained construction.
    pub fn with_radar(mut self, radar: RadarTheme) -> Self {
        self.radar = radar;
        self
    }

    /// Sets [`Self::range_bars`], for chained construction.
    pub fn with_range_bars(mut self, range_bars: RangeBarTheme) -> Self {
        self.range_bars = range_bars;
        self
    }

    /// Sets [`Self::ternary`], for chained construction.
    pub fn with_ternary(mut self, ternary: TernaryTheme) -> Self {
        self.ternary = ternary;
        self
    }

    /// Sets [`Self::parallel`], for chained construction.
    pub fn with_parallel(mut self, parallel: ParallelTheme) -> Self {
        self.parallel = parallel;
        self
    }

    /// Sets [`Self::surfaces`], for chained construction.
    pub fn with_surfaces(mut self, surfaces: SurfaceTheme) -> Self {
        self.surfaces = surfaces;
        self
    }

    /// Sets [`Self::energy_levels`], for chained construction.
    pub fn with_energy_levels(mut self, energy_levels: EnergyLevelTheme) -> Self {
        self.energy_levels = energy_levels;
        self
    }

    /// Sets [`Self::feynman`], for chained construction.
    pub fn with_feynman(mut self, feynman: FeynmanTheme) -> Self {
        self.feynman = feynman;
        self
    }
}

/// Lines, markers, stems and error bars of x-y and ternary series, and the
/// polylines of streamline and parallel series.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct LineTheme {
    pub line_width: f32,
    /// The opacity of a filled line's fill, in the line's colour; `None`
    /// keeps each fill's own colour.
    pub fill_opacity: Option<f32>,
    pub marker_size: f32,
    /// The opacity of every marker, in its colour; `None` keeps each
    /// marker's own alpha. A marker coloured through the colourbar takes
    /// its alpha from the map.
    pub marker_opacity: Option<f32>,
    pub stem_width: f32,
    /// The opacity of every stem, in its colour; `None` keeps each stem's
    /// own alpha.
    pub stem_opacity: Option<f32>,
    pub error_bar_width: f32,
    pub error_cap_width: f32,
    /// The length of an error bar's cap, logical pixels.
    pub error_cap_size: f32,
}

impl LineTheme {
    /// The documented default look, as `LineTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::line_width`], for chained construction.
    pub fn with_line_width(mut self, line_width: f32) -> Self {
        self.line_width = line_width;
        self
    }

    /// Sets [`Self::fill_opacity`], for chained construction.
    pub fn with_fill_opacity(mut self, fill_opacity: Option<f32>) -> Self {
        self.fill_opacity = fill_opacity;
        self
    }

    /// Sets [`Self::marker_size`], for chained construction.
    pub fn with_marker_size(mut self, marker_size: f32) -> Self {
        self.marker_size = marker_size;
        self
    }

    /// Sets [`Self::marker_opacity`], for chained construction.
    pub fn with_marker_opacity(mut self, marker_opacity: Option<f32>) -> Self {
        self.marker_opacity = marker_opacity;
        self
    }

    /// Sets [`Self::stem_width`], for chained construction.
    pub fn with_stem_width(mut self, stem_width: f32) -> Self {
        self.stem_width = stem_width;
        self
    }

    /// Sets [`Self::stem_opacity`], for chained construction.
    pub fn with_stem_opacity(mut self, stem_opacity: Option<f32>) -> Self {
        self.stem_opacity = stem_opacity;
        self
    }

    /// Sets [`Self::error_bar_width`], for chained construction.
    pub fn with_error_bar_width(mut self, error_bar_width: f32) -> Self {
        self.error_bar_width = error_bar_width;
        self
    }

    /// Sets [`Self::error_cap_width`], for chained construction.
    pub fn with_error_cap_width(mut self, error_cap_width: f32) -> Self {
        self.error_cap_width = error_cap_width;
        self
    }

    /// Sets [`Self::error_cap_size`], for chained construction.
    pub fn with_error_cap_size(mut self, error_cap_size: f32) -> Self {
        self.error_cap_size = error_cap_size;
        self
    }
}

/// Histogram bars, category bars and the bars of range series.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct BarTheme {
    /// A histogram bar's border.
    pub border_color: Color,
    pub border_width: f32,
    /// The space between neighbouring histogram bars, logical pixels.
    pub gap: f32,
    pub material: Material,
    /// A category or range bar's corner radius, logical pixels; only the
    /// exposed end of a stack is rounded.
    pub corner_radius: f32,
    /// The strength of a category or range bar's material texture, `0..=1`.
    pub texture_strength: f32,
    pub gloss: f32,
    pub outline: bool,
    pub outline_width: f32,
    pub outline_color: Color,
    /// Whether the bars of a chart with one category-bar series take one
    /// palette colour per category ([`Theme::apply`] writes them as the
    /// series' per-bar colours), in reading order: left to right, and top
    /// to bottom for horizontal bars. `false` keeps the per-bar colours.
    pub color_by_category: bool,
}

impl BarTheme {
    /// The documented default look, as `BarTheme::default()`.
    pub fn new() -> Self {
        Self::default()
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

    /// Sets [`Self::gap`], for chained construction.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::corner_radius`], for chained construction.
    pub fn with_corner_radius(mut self, corner_radius: f32) -> Self {
        self.corner_radius = corner_radius;
        self
    }

    /// Sets [`Self::texture_strength`], for chained construction.
    pub fn with_texture_strength(mut self, texture_strength: f32) -> Self {
        self.texture_strength = texture_strength;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: bool) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::outline_width`], for chained construction.
    pub fn with_outline_width(mut self, outline_width: f32) -> Self {
        self.outline_width = outline_width;
        self
    }

    /// Sets [`Self::outline_color`], for chained construction.
    pub fn with_outline_color(mut self, outline_color: Color) -> Self {
        self.outline_color = outline_color;
        self
    }

    /// Sets [`Self::color_by_category`], for chained construction.
    pub fn with_color_by_category(mut self, color_by_category: bool) -> Self {
        self.color_by_category = color_by_category;
        self
    }
}

/// Box plots, violins and the raw points beside them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct BoxTheme {
    pub material: Material,
    pub gloss: f32,
    /// The outlines, medians, whiskers and raw points.
    pub ink: Color,
    /// Whether a box is outlined.
    pub outline: bool,
    pub outline_width: f32,
    pub median_width: f32,
    pub whisker_width: f32,
    /// Whether a whisker ends in a cap.
    pub caps: bool,
    /// Whether a violin half is outlined, in [`Self::ink`] at
    /// [`Self::outline_width`]. A half with a fill of its own takes the
    /// series' palette colour, and the high half of a violin with two
    /// such halves the colour after it.
    pub violin_outline: bool,
    pub mean_color: Color,
    pub outlier_color: Color,
    pub point_size: f32,
    /// The opacity of the raw points, in [`Self::ink`]; `None` keeps each
    /// series' own alpha.
    pub point_opacity: Option<f32>,
    /// Whether the boxes of a chart with one box plot series take one
    /// palette colour per category ([`Theme::apply`] writes them as the
    /// series' per-box colours), in reading order: left to right, and top
    /// to bottom for horizontal boxes. A violin half without a fill of its
    /// own follows its box. `false` keeps the per-box colours.
    pub color_by_category: bool,
}

impl BoxTheme {
    /// The documented default look, as `BoxTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::ink`], for chained construction.
    pub fn with_ink(mut self, ink: Color) -> Self {
        self.ink = ink;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: bool) -> Self {
        self.outline = outline;
        self
    }

    /// Sets [`Self::outline_width`], for chained construction.
    pub fn with_outline_width(mut self, outline_width: f32) -> Self {
        self.outline_width = outline_width;
        self
    }

    /// Sets [`Self::median_width`], for chained construction.
    pub fn with_median_width(mut self, median_width: f32) -> Self {
        self.median_width = median_width;
        self
    }

    /// Sets [`Self::whisker_width`], for chained construction.
    pub fn with_whisker_width(mut self, whisker_width: f32) -> Self {
        self.whisker_width = whisker_width;
        self
    }

    /// Sets [`Self::caps`], for chained construction.
    pub fn with_caps(mut self, caps: bool) -> Self {
        self.caps = caps;
        self
    }

    /// Sets [`Self::violin_outline`], for chained construction.
    pub fn with_violin_outline(mut self, violin_outline: bool) -> Self {
        self.violin_outline = violin_outline;
        self
    }

    /// Sets [`Self::mean_color`], for chained construction.
    pub fn with_mean_color(mut self, mean_color: Color) -> Self {
        self.mean_color = mean_color;
        self
    }

    /// Sets [`Self::outlier_color`], for chained construction.
    pub fn with_outlier_color(mut self, outlier_color: Color) -> Self {
        self.outlier_color = outlier_color;
        self
    }

    /// Sets [`Self::point_size`], for chained construction.
    pub fn with_point_size(mut self, point_size: f32) -> Self {
        self.point_size = point_size;
        self
    }

    /// Sets [`Self::point_opacity`], for chained construction.
    pub fn with_point_opacity(mut self, point_opacity: Option<f32>) -> Self {
        self.point_opacity = point_opacity;
        self
    }

    /// Sets [`Self::color_by_category`], for chained construction.
    pub fn with_color_by_category(mut self, color_by_category: bool) -> Self {
        self.color_by_category = color_by_category;
        self
    }
}

/// A text's colour and size.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct TextLook {
    pub color: Color,
    pub size: f32,
}

impl TextLook {
    /// The documented default look, as `TextLook::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::color`], for chained construction.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets [`Self::size`], for chained construction.
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

/// Heatmaps, contours, hexbins and meshes: the colourbar's map, the colour
/// of cells it cannot place, the fill's opacity, and the contour lines and
/// labels. Which levels are drawn, whether they are labelled and how far
/// apart the labels sit stay.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct FieldTheme {
    pub colormap: ColorMap,
    pub nan_color: Color,
    /// The opacity of a field or mesh fill; `None` keeps each fill's own.
    pub fill_opacity: Option<f32>,
    /// The contour lines' colour; `None` is the series' palette colour.
    pub contour_color: Option<Color>,
    pub contour_width: f32,
    /// Each contour level in the colour map's colour at that level, its
    /// red, green and blue multiplied by this factor (`1.0` is the map's
    /// own colour, less is darker) so that lines over a pale stretch of the
    /// map stay visible. The level's place on the map is the chart's
    /// colourbar's, so only [`Theme::apply`] writes it, to a chart with a
    /// colourbar; `None` keeps each series' own per-level colours.
    pub contour_shade: Option<f32>,
    pub contour_label_color: Color,
    pub contour_label_size: f32,
    /// The space around a contour label, logical pixels: the gap it leaves
    /// in its line.
    pub contour_label_padding: f32,
    /// The fill behind each contour label (`ContourLabelConfig::bg_color`,
    /// #357); `None` draws the text alone. The documented look puts a
    /// translucent white plate behind its black labels so they read on
    /// either end of a map.
    pub contour_label_background: Option<Color>,
    /// The contour lines' colour on a field or mesh without a fill (#357):
    /// its lines are drawn straight on the plot background, which an ink
    /// chosen for a map's colours may vanish into. `None` takes
    /// [`Self::contour_color`], as a filled field does.
    pub unfilled_contour_color: Option<Color>,
    /// The contour labels' colour on a field without a fill (#357);
    /// `None` takes [`Self::contour_label_color`].
    pub unfilled_contour_label_color: Option<Color>,
}

impl FieldTheme {
    /// The documented default look, as `FieldTheme::default()`.
    pub fn new() -> Self {
        Self::default()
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

    /// Sets [`Self::fill_opacity`], for chained construction.
    pub fn with_fill_opacity(mut self, fill_opacity: Option<f32>) -> Self {
        self.fill_opacity = fill_opacity;
        self
    }

    /// Sets [`Self::contour_color`], for chained construction.
    pub fn with_contour_color(mut self, contour_color: Option<Color>) -> Self {
        self.contour_color = contour_color;
        self
    }

    /// Sets [`Self::contour_width`], for chained construction.
    pub fn with_contour_width(mut self, contour_width: f32) -> Self {
        self.contour_width = contour_width;
        self
    }

    /// Sets [`Self::contour_shade`], for chained construction.
    pub fn with_contour_shade(mut self, contour_shade: Option<f32>) -> Self {
        self.contour_shade = contour_shade;
        self
    }

    /// Sets [`Self::contour_label_color`], for chained construction.
    pub fn with_contour_label_color(mut self, contour_label_color: Color) -> Self {
        self.contour_label_color = contour_label_color;
        self
    }

    /// Sets [`Self::contour_label_size`], for chained construction.
    pub fn with_contour_label_size(mut self, contour_label_size: f32) -> Self {
        self.contour_label_size = contour_label_size;
        self
    }

    /// Sets [`Self::contour_label_padding`], for chained construction.
    pub fn with_contour_label_padding(mut self, contour_label_padding: f32) -> Self {
        self.contour_label_padding = contour_label_padding;
        self
    }

    /// Sets [`Self::contour_label_background`], for chained construction.
    pub fn with_contour_label_background(
        mut self,
        contour_label_background: Option<Color>,
    ) -> Self {
        self.contour_label_background = contour_label_background;
        self
    }

    /// Sets [`Self::unfilled_contour_color`], for chained construction.
    pub fn with_unfilled_contour_color(mut self, unfilled_contour_color: Option<Color>) -> Self {
        self.unfilled_contour_color = unfilled_contour_color;
        self
    }

    /// Sets [`Self::unfilled_contour_label_color`], for chained construction.
    pub fn with_unfilled_contour_label_color(
        mut self,
        unfilled_contour_label_color: Option<Color>,
    ) -> Self {
        self.unfilled_contour_label_color = unfilled_contour_label_color;
        self
    }
}

/// Vector arrows.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct VectorTheme {
    pub width_px: f32,
    pub head_length_px: f32,
    pub head_width_px: f32,
}

impl VectorTheme {
    /// The documented default look, as `VectorTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::width_px`], for chained construction.
    pub fn with_width_px(mut self, width_px: f32) -> Self {
        self.width_px = width_px;
        self
    }

    /// Sets [`Self::head_length_px`], for chained construction.
    pub fn with_head_length_px(mut self, head_length_px: f32) -> Self {
        self.head_length_px = head_length_px;
        self
    }

    /// Sets [`Self::head_width_px`], for chained construction.
    pub fn with_head_width_px(mut self, head_width_px: f32) -> Self {
        self.head_width_px = head_width_px;
        self
    }
}

/// Radar outlines; `None` keeps each series' own value.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct RadarTheme {
    pub line_width_px: Option<f32>,
    pub marker_size_px: Option<f32>,
    pub fill_opacity: Option<f32>,
}

impl RadarTheme {
    /// The documented default look, as `RadarTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::line_width_px`], for chained construction.
    pub fn with_line_width_px(mut self, line_width_px: Option<f32>) -> Self {
        self.line_width_px = line_width_px;
        self
    }

    /// Sets [`Self::marker_size_px`], for chained construction.
    pub fn with_marker_size_px(mut self, marker_size_px: Option<f32>) -> Self {
        self.marker_size_px = marker_size_px;
        self
    }

    /// Sets [`Self::fill_opacity`], for chained construction.
    pub fn with_fill_opacity(mut self, fill_opacity: Option<f32>) -> Self {
        self.fill_opacity = fill_opacity;
        self
    }
}

/// Range bars: the bars take [`BarTheme`]'s material and corners; these
/// are the colours that carry a bar's meaning, the whiskers, the connector
/// and the unfinished part of a bar with progress. The theme never chooses
/// how a series is coloured ([`crate::data_config::RangeColor`]): it
/// recolours the colouring the series has. A series coloured by row takes
/// the theme's [`SeriesTheme::palette`] as its row colours.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct RangeBarTheme {
    /// The rising bars of a series coloured by direction; `None` keeps the
    /// series' own.
    pub up: Option<Color>,
    /// The falling bars of a series coloured by direction; `None` keeps the
    /// series' own.
    pub down: Option<Color>,
    /// The total bars of a series coloured by direction with a total flag;
    /// `None` keeps the series' own.
    pub total: Option<Color>,
    /// The state colours of a series coloured by state: state `k` takes
    /// `states[k % states.len()]`. Empty keeps every state colour.
    pub states: Vec<Color>,
    pub whisker_width: f32,
    pub connector_color: Color,
    pub connector_width: f32,
    /// The opacity of a bar's unfinished part; `None` keeps the series'
    /// own.
    pub remaining_opacity: Option<f32>,
}

impl RangeBarTheme {
    /// The documented default look, as `RangeBarTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::up`], for chained construction.
    pub fn with_up(mut self, up: Option<Color>) -> Self {
        self.up = up;
        self
    }

    /// Sets [`Self::down`], for chained construction.
    pub fn with_down(mut self, down: Option<Color>) -> Self {
        self.down = down;
        self
    }

    /// Sets [`Self::total`], for chained construction.
    pub fn with_total(mut self, total: Option<Color>) -> Self {
        self.total = total;
        self
    }

    /// Sets [`Self::states`], for chained construction.
    pub fn with_states(mut self, states: Vec<Color>) -> Self {
        self.states = states;
        self
    }

    /// Sets [`Self::whisker_width`], for chained construction.
    pub fn with_whisker_width(mut self, whisker_width: f32) -> Self {
        self.whisker_width = whisker_width;
        self
    }

    /// Sets [`Self::connector_color`], for chained construction.
    pub fn with_connector_color(mut self, connector_color: Color) -> Self {
        self.connector_color = connector_color;
        self
    }

    /// Sets [`Self::connector_width`], for chained construction.
    pub fn with_connector_width(mut self, connector_width: f32) -> Self {
        self.connector_width = connector_width;
        self
    }

    /// Sets [`Self::remaining_opacity`], for chained construction.
    pub fn with_remaining_opacity(mut self, remaining_opacity: Option<f32>) -> Self {
        self.remaining_opacity = remaining_opacity;
        self
    }
}

/// Ternary region fills and their outlines.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct TernaryTheme {
    /// The fill colours of the series that fill a region: series `i` takes
    /// `regions[i % regions.len()]`. Empty keeps every region colour.
    pub regions: Vec<Color>,
    pub region_opacity: f32,
    /// The outline of a filled region, the series' line: its colour and
    /// width. `None` leaves the line to the palette and the line part, as
    /// any other line.
    pub region_outline: Option<(Color, f32)>,
}

impl TernaryTheme {
    /// The documented default look, as `TernaryTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::regions`], for chained construction.
    pub fn with_regions(mut self, regions: Vec<Color>) -> Self {
        self.regions = regions;
        self
    }

    /// Sets [`Self::region_opacity`], for chained construction.
    pub fn with_region_opacity(mut self, region_opacity: f32) -> Self {
        self.region_opacity = region_opacity;
        self
    }

    /// Sets [`Self::region_outline`], for chained construction.
    pub fn with_region_outline(mut self, region_outline: Option<(Color, f32)>) -> Self {
        self.region_outline = region_outline;
        self
    }
}

/// Parallel coordinates: the axes take the chrome's frame and tick labels,
/// the rows the line part.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct ParallelTheme {
    /// The size of the axis names, the labels of the category axis.
    pub name_size: f32,
    /// The box behind every parallel axis's tick label
    /// ([`crate::parallel::ParallelOptions::label_backdrop`]); `None` draws
    /// none.
    pub label_backdrop: Option<Color>,
    /// The opacity of every row in its colour; `None` keeps each row's own
    /// alpha. A row coloured through the colourbar takes its alpha from the
    /// map.
    pub line_opacity: Option<f32>,
}

impl ParallelTheme {
    /// The documented default look, as `ParallelTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::name_size`], for chained construction.
    pub fn with_name_size(mut self, name_size: f32) -> Self {
        self.name_size = name_size;
        self
    }

    /// Sets [`Self::label_backdrop`], for chained construction.
    pub fn with_label_backdrop(mut self, label_backdrop: Option<Color>) -> Self {
        self.label_backdrop = label_backdrop;
        self
    }

    /// Sets [`Self::line_opacity`], for chained construction.
    pub fn with_line_opacity(mut self, line_opacity: Option<f32>) -> Self {
        self.line_opacity = line_opacity;
        self
    }
}

/// 3D surfaces and their lighting response.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct SurfaceTheme {
    pub material: Material,
    pub gloss: f32,
    /// Whether a surface draws its wireframe. A [`ChartKind::Surface3d`]
    /// theme decides it for every filled field and mesh, which that chart
    /// draws as surfaces; a theme of another kind leaves it as each series
    /// has it.
    pub wireframe: bool,
    /// A wireframe's colour and width, when the surface has one.
    pub wireframe_color: Color,
    pub wireframe_width: f32,
}

impl SurfaceTheme {
    /// The documented default look, as `SurfaceTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::wireframe`], for chained construction.
    pub fn with_wireframe(mut self, wireframe: bool) -> Self {
        self.wireframe = wireframe;
        self
    }

    /// Sets [`Self::wireframe_color`], for chained construction.
    pub fn with_wireframe_color(mut self, wireframe_color: Color) -> Self {
        self.wireframe_color = wireframe_color;
        self
    }

    /// Sets [`Self::wireframe_width`], for chained construction.
    pub fn with_wireframe_width(mut self, wireframe_width: f32) -> Self {
        self.wireframe_width = wireframe_width;
        self
    }
}

/// Energy-level (Grotrian) diagrams. The levels take the cycle colour.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct EnergyLevelTheme {
    /// The frame a chart of these series takes.
    pub axis_preset: AxisPreset,
    pub level_width: f32,
    pub limit_color: Color,
    pub limit_width: f32,
    pub transition_color: Color,
    pub transition_width: f32,
    /// The transition arrowheads' length and width, logical pixels (#357);
    /// `None` keeps each series' own.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub head_length: Option<f32>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub head_width: Option<f32>,
    pub band_fill: Color,
    /// The level labels; `None`, here and below, keeps each text's own
    /// colour and size.
    pub level_labels: Option<TextLook>,
    /// The transitions' labels: the host's, and the ones the renderer
    /// writes from the wavelengths.
    pub transition_labels: Option<TextLook>,
    /// The ionization limits' labels.
    pub limit_labels: Option<TextLook>,
    /// The level bands' labels.
    pub band_labels: Option<TextLook>,
    /// The headers over groups of term columns: the category groups of an
    /// [`ChartKind::EnergyLevels`] chart's column axis.
    pub group_headers: Option<TextLook>,
    /// The term columns' rich labels on that axis. A plain label is a tick
    /// label and takes the chrome's.
    pub column_labels: Option<TextLook>,
    /// The fill of the continuum above each ionization limit: the spans
    /// `EnergyLevelSeries::write_continuum` wrote into the chart's
    /// annotation layer, which [`Theme::apply`] recolours. `None` keeps
    /// their fill.
    pub continuum_fill: Option<Color>,
}

impl EnergyLevelTheme {
    /// The documented default look, as `EnergyLevelTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::axis_preset`], for chained construction.
    pub fn with_axis_preset(mut self, axis_preset: AxisPreset) -> Self {
        self.axis_preset = axis_preset;
        self
    }

    /// Sets [`Self::level_width`], for chained construction.
    pub fn with_level_width(mut self, level_width: f32) -> Self {
        self.level_width = level_width;
        self
    }

    /// Sets [`Self::limit_color`], for chained construction.
    pub fn with_limit_color(mut self, limit_color: Color) -> Self {
        self.limit_color = limit_color;
        self
    }

    /// Sets [`Self::limit_width`], for chained construction.
    pub fn with_limit_width(mut self, limit_width: f32) -> Self {
        self.limit_width = limit_width;
        self
    }

    /// Sets [`Self::transition_color`], for chained construction.
    pub fn with_transition_color(mut self, transition_color: Color) -> Self {
        self.transition_color = transition_color;
        self
    }

    /// Sets [`Self::transition_width`], for chained construction.
    pub fn with_transition_width(mut self, transition_width: f32) -> Self {
        self.transition_width = transition_width;
        self
    }

    /// Sets [`Self::head_length`], for chained construction.
    pub fn with_head_length(mut self, head_length: Option<f32>) -> Self {
        self.head_length = head_length;
        self
    }

    /// Sets [`Self::head_width`], for chained construction.
    pub fn with_head_width(mut self, head_width: Option<f32>) -> Self {
        self.head_width = head_width;
        self
    }

    /// Sets [`Self::band_fill`], for chained construction.
    pub fn with_band_fill(mut self, band_fill: Color) -> Self {
        self.band_fill = band_fill;
        self
    }

    /// Sets [`Self::level_labels`], for chained construction.
    pub fn with_level_labels(mut self, level_labels: Option<TextLook>) -> Self {
        self.level_labels = level_labels;
        self
    }

    /// Sets [`Self::transition_labels`], for chained construction.
    pub fn with_transition_labels(mut self, transition_labels: Option<TextLook>) -> Self {
        self.transition_labels = transition_labels;
        self
    }

    /// Sets [`Self::limit_labels`], for chained construction.
    pub fn with_limit_labels(mut self, limit_labels: Option<TextLook>) -> Self {
        self.limit_labels = limit_labels;
        self
    }

    /// Sets [`Self::band_labels`], for chained construction.
    pub fn with_band_labels(mut self, band_labels: Option<TextLook>) -> Self {
        self.band_labels = band_labels;
        self
    }

    /// Sets [`Self::group_headers`], for chained construction.
    pub fn with_group_headers(mut self, group_headers: Option<TextLook>) -> Self {
        self.group_headers = group_headers;
        self
    }

    /// Sets [`Self::column_labels`], for chained construction.
    pub fn with_column_labels(mut self, column_labels: Option<TextLook>) -> Self {
        self.column_labels = column_labels;
        self
    }

    /// Sets [`Self::continuum_fill`], for chained construction.
    pub fn with_continuum_fill(mut self, continuum_fill: Option<Color>) -> Self {
        self.continuum_fill = continuum_fill;
        self
    }
}

/// Feynman diagrams. The lines take the cycle colour unless their particle
/// has a colour of its own here.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct FeynmanTheme {
    /// The frame a chart of these series takes.
    pub axis_preset: AxisPreset,
    pub width: f32,
    /// A photon's and a boson's wave.
    pub wave: Wiggle,
    /// A gluon's coil.
    pub coil: Wiggle,
    /// The arrowheads' length and width, logical pixels.
    pub head_length: f32,
    pub head_width: f32,
    pub dot_radius: f32,
    /// The factor the labels are drawn at (`FeynmanStyle::label_scale`):
    /// the label looks below give the stored size, and the series draws it
    /// this much larger, as it draws a label the host adds later.
    pub label_scale: f32,
    /// The colour of photon and graviton lines; `None`, here and below,
    /// keeps each line's own colour.
    pub photon: Option<Color>,
    pub gluon: Option<Color>,
    /// The colour of charged boson lines (a W).
    pub boson: Option<Color>,
    /// The colour of scalar and charged scalar lines.
    pub scalar: Option<Color>,
    /// The vertices' labels; `None` keeps each label's own colour and
    /// size.
    pub vertex_labels: Option<TextLook>,
    /// The propagators' labels and their momentum arrows' labels; `None`
    /// keeps each label's own colour and size.
    pub line_labels: Option<TextLook>,
}

impl FeynmanTheme {
    /// The documented default look, as `FeynmanTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::axis_preset`], for chained construction.
    pub fn with_axis_preset(mut self, axis_preset: AxisPreset) -> Self {
        self.axis_preset = axis_preset;
        self
    }

    /// Sets [`Self::width`], for chained construction.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets [`Self::wave`], for chained construction.
    pub fn with_wave(mut self, wave: Wiggle) -> Self {
        self.wave = wave;
        self
    }

    /// Sets [`Self::coil`], for chained construction.
    pub fn with_coil(mut self, coil: Wiggle) -> Self {
        self.coil = coil;
        self
    }

    /// Sets [`Self::head_length`], for chained construction.
    pub fn with_head_length(mut self, head_length: f32) -> Self {
        self.head_length = head_length;
        self
    }

    /// Sets [`Self::head_width`], for chained construction.
    pub fn with_head_width(mut self, head_width: f32) -> Self {
        self.head_width = head_width;
        self
    }

    /// Sets [`Self::dot_radius`], for chained construction.
    pub fn with_dot_radius(mut self, dot_radius: f32) -> Self {
        self.dot_radius = dot_radius;
        self
    }

    /// Sets [`Self::label_scale`], for chained construction.
    pub fn with_label_scale(mut self, label_scale: f32) -> Self {
        self.label_scale = label_scale;
        self
    }

    /// Sets [`Self::photon`], for chained construction.
    pub fn with_photon(mut self, photon: Option<Color>) -> Self {
        self.photon = photon;
        self
    }

    /// Sets [`Self::gluon`], for chained construction.
    pub fn with_gluon(mut self, gluon: Option<Color>) -> Self {
        self.gluon = gluon;
        self
    }

    /// Sets [`Self::boson`], for chained construction.
    pub fn with_boson(mut self, boson: Option<Color>) -> Self {
        self.boson = boson;
        self
    }

    /// Sets [`Self::scalar`], for chained construction.
    pub fn with_scalar(mut self, scalar: Option<Color>) -> Self {
        self.scalar = scalar;
        self
    }

    /// Sets [`Self::vertex_labels`], for chained construction.
    pub fn with_vertex_labels(mut self, vertex_labels: Option<TextLook>) -> Self {
        self.vertex_labels = vertex_labels;
        self
    }

    /// Sets [`Self::line_labels`], for chained construction.
    pub fn with_line_labels(mut self, line_labels: Option<TextLook>) -> Self {
        self.line_labels = line_labels;
        self
    }
}

/// A radial (pie, donut, sunburst) chart's look (#291). The radial chart is
/// a model of its own, so its themes are too: a family's radial member
/// ([`ThemeFamily::radial`], applied by name with
/// [`crate::radial::RadialChart::apply_theme`]) or a custom value, which
/// [`RadialTheme::apply`] writes. Its top-level slices take
/// the palette; values, labels, the slice structure, the kind (pie or
/// donut, and the hole), the light, the hover response and, unless the
/// theme has a [`RadialTheme::typeface`], the font family stay, and so
/// does a slice's own style.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct RadialTheme {
    /// Slice `i` of the top level takes `palette[i % palette.len()]`;
    /// empty keeps every slice colour.
    pub palette: Vec<Color>,
    /// The colours below the top level: child `i` of a slice (a sunburst's
    /// nested rings, the detail chart of a split slice) takes its parent's
    /// colour moved towards the background, keeping `(1 - child_tint)`
    /// to the power `i + 1` of it, so each ring is paler than the one
    /// inside it and siblings step apart. `None` keeps every child colour.
    pub child_tint: Option<f32>,
    pub background: Color,
    /// The labels and the chart title.
    pub label_color: Color,
    pub font_size: f32,
    /// The chart title's size.
    pub title_size: f32,
    /// The families of the labels ([`Typeface::text`]) and the chart
    /// title ([`Typeface::title`]), #527; `None` keeps the chart's own.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub typeface: Option<Typeface>,
    pub material: Material,
    pub gloss: f32,
    pub roughness: f32,
    pub texture_strength: f32,
    pub texture_scale: f32,
    pub shadow: bool,
    /// The camera's tilt, degrees; zero is a flat top view.
    pub tilt_degrees: f32,
    /// The extrusion height as a share of the radius.
    pub depth: f32,
    pub bevel: f32,
    /// The gap between slices, degrees.
    pub gap_degrees: f32,
    pub inner_corner: f32,
    pub outer_corner: f32,
    /// The rim and separator lines, their width and colour.
    pub outline: RadialOutline,
}

impl RadialTheme {
    /// The documented default look, as `RadialTheme::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets [`Self::child_tint`], for chained construction.
    pub fn with_child_tint(mut self, child_tint: Option<f32>) -> Self {
        self.child_tint = child_tint;
        self
    }

    /// Sets [`Self::background`], for chained construction.
    pub fn with_background(mut self, background: Color) -> Self {
        self.background = background;
        self
    }

    /// Sets [`Self::label_color`], for chained construction.
    pub fn with_label_color(mut self, label_color: Color) -> Self {
        self.label_color = label_color;
        self
    }

    /// Sets [`Self::font_size`], for chained construction.
    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Sets [`Self::title_size`], for chained construction.
    pub fn with_title_size(mut self, title_size: f32) -> Self {
        self.title_size = title_size;
        self
    }

    /// Sets [`Self::typeface`], for chained construction.
    pub fn with_typeface(mut self, typeface: Option<Typeface>) -> Self {
        self.typeface = typeface;
        self
    }

    /// Sets [`Self::material`], for chained construction.
    pub fn with_material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// Sets [`Self::gloss`], for chained construction.
    pub fn with_gloss(mut self, gloss: f32) -> Self {
        self.gloss = gloss;
        self
    }

    /// Sets [`Self::roughness`], for chained construction.
    pub fn with_roughness(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
        self
    }

    /// Sets [`Self::texture_strength`], for chained construction.
    pub fn with_texture_strength(mut self, texture_strength: f32) -> Self {
        self.texture_strength = texture_strength;
        self
    }

    /// Sets [`Self::texture_scale`], for chained construction.
    pub fn with_texture_scale(mut self, texture_scale: f32) -> Self {
        self.texture_scale = texture_scale;
        self
    }

    /// Sets [`Self::shadow`], for chained construction.
    pub fn with_shadow(mut self, shadow: bool) -> Self {
        self.shadow = shadow;
        self
    }

    /// Sets [`Self::tilt_degrees`], for chained construction.
    pub fn with_tilt_degrees(mut self, tilt_degrees: f32) -> Self {
        self.tilt_degrees = tilt_degrees;
        self
    }

    /// Sets [`Self::depth`], for chained construction.
    pub fn with_depth(mut self, depth: f32) -> Self {
        self.depth = depth;
        self
    }

    /// Sets [`Self::bevel`], for chained construction.
    pub fn with_bevel(mut self, bevel: f32) -> Self {
        self.bevel = bevel;
        self
    }

    /// Sets [`Self::gap_degrees`], for chained construction.
    pub fn with_gap_degrees(mut self, gap_degrees: f32) -> Self {
        self.gap_degrees = gap_degrees;
        self
    }

    /// Sets [`Self::inner_corner`], for chained construction.
    pub fn with_inner_corner(mut self, inner_corner: f32) -> Self {
        self.inner_corner = inner_corner;
        self
    }

    /// Sets [`Self::outer_corner`], for chained construction.
    pub fn with_outer_corner(mut self, outer_corner: f32) -> Self {
        self.outer_corner = outer_corner;
        self
    }

    /// Sets [`Self::outline`], for chained construction.
    pub fn with_outline(mut self, outline: RadialOutline) -> Self {
        self.outline = outline;
        self
    }
}

/// The defaults of a theme and its parts are the documented default look
/// of a line chart (the look a default document draws with): the values a theme object a host
/// saved before a field was added reads for that field (the `serde`
/// feature), as the document format's defaults do.
impl Default for Theme {
    fn default() -> Self {
        Self::documented(ChartKind::Line)
    }
}

macro_rules! part_defaults {
    ($($part:ty => |$theme:ident| $value:expr;)*) => {$(
        impl Default for $part {
            fn default() -> Self {
                let $theme = Theme::default();
                $value
            }
        }
    )*};
}

part_defaults! {
    ChromeTheme => |theme| theme.chrome;
    ColorBarTheme => |theme| theme.chrome.colorbar;
    GridTheme => |theme| theme.chrome.grid;
    GridLine => |theme| theme.chrome.grid.major_x;
    HighlightTheme => |theme| theme.chrome.highlight;
    SeriesTheme => |theme| theme.series;
    LineTheme => |theme| theme.series.lines;
    BarTheme => |theme| theme.series.bars;
    BoxTheme => |theme| theme.series.boxes;
    FieldTheme => |theme| theme.series.fields;
    VectorTheme => |theme| theme.series.vectors;
    RadarTheme => |theme| theme.series.radar;
    RangeBarTheme => |theme| theme.series.range_bars;
    TernaryTheme => |theme| theme.series.ternary;
    ParallelTheme => |theme| theme.series.parallel;
    SurfaceTheme => |theme| theme.series.surfaces;
    EnergyLevelTheme => |theme| theme.series.energy_levels;
    FeynmanTheme => |theme| theme.series.feynman;
    TextLook => |theme| TextLook {
        color: theme.chrome.label_ink,
        size: theme.chrome.tick_label_size,
    };
}

/// The documented default radial look.
impl Default for RadialTheme {
    fn default() -> Self {
        Self::documented()
    }
}

/// Why a theme was not applied. Nothing is changed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThemeError {
    /// A chart in scope is of another kind than a custom theme is made
    /// for ([`Theme::apply`]); a family fits every kind.
    WrongKind {
        /// The theme's [`Theme::kind`].
        theme: ChartKind,
        /// The kind of the chart that refused it.
        chart: ChartKind,
        /// The chart: [`LayerRef::Base`] or a [`LayerRef::Subplot`].
        layer: LayerRef,
    },
    /// The theme's draw style cannot draw a series in scope: the renderer
    /// would drop it (`renderer::draw_style_supports`). Only a custom
    /// theme can be refused so: every family member draws in the Precise
    /// style. The model cannot tell; [`Theme::apply_to_its_kind`] takes the
    /// answer as an argument, and the renderer's `Chart` methods and the
    /// web wrappers check it before applying.
    UnsupportedDrawStyle { series_id: String },
    /// The name is not a family's.
    UnknownName {
        name: String,
        /// The names that work: [`ThemeFamily::NAMES`].
        names: &'static [&'static str],
    },
    /// A subplot index past the chart's subplots, in a
    /// [`ThemeScope::Subplots`] or [`ThemeScope::BaseAnd`] or given for a
    /// subplot's theme.
    SubplotIndex(SubplotIndexError),
}

/// A subplot index past the chart's subplots (`RuleKind::SubplotIndex`):
/// refused by the subplot setters and getters and, inside
/// [`ThemeError::SubplotIndex`], by a theme scope.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubplotIndexError {
    /// The index asked for.
    pub index: usize,
    /// How many subplots the chart has.
    pub count: usize,
}

impl SubplotIndexError {
    /// Every field, for the renderer and the web crate that build this
    /// result; hosts read it. Not a host API (#551).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(index: usize, count: usize) -> Self {
        Self { index, count }
    }
}

impl SubplotIndexError {
    /// `Ok(())` when `index` is one of `count` subplots, the error otherwise.
    pub fn check(index: usize, count: usize) -> Result<(), Self> {
        if index < count {
            Ok(())
        } else {
            Err(Self { index, count })
        }
    }
}

impl std::fmt::Display for SubplotIndexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { index, count } = *self;
        write!(f, "{}: no subplot {index}, ", crate::RuleKind::SubplotIndex)?;
        match count {
            0 => write!(f, "the chart has no subplots"),
            1 => write!(f, "the chart has one subplot (index 0)"),
            _ => write!(
                f,
                "the chart has {count} subplots (indices 0 to {})",
                count - 1
            ),
        }
    }
}

impl std::error::Error for SubplotIndexError {}

impl From<SubplotIndexError> for ThemeError {
    fn from(error: SubplotIndexError) -> Self {
        Self::SubplotIndex(error)
    }
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongKind {
                theme,
                chart,
                layer,
            } => {
                write!(
                    f,
                    "a {theme} theme does not apply to the {chart} chart at {layer:?}: "
                )?;
                // Name a scope that leaves the refusing chart out.
                match layer {
                    LayerRef::Subplot(index) => write!(
                        f,
                        "leave subplot {index} out of the scope (ThemeScope::Base, or \
                         Subplots / BaseAnd without {index}), "
                    )?,
                    _ => write!(
                        f,
                        "leave the base chart out of the scope (ThemeScope::Subplots with the \
                         {theme} subplots), "
                    )?,
                }
                write!(
                    f,
                    "apply it to the charts of its kind (apply_custom_theme skips the \
                     others), or use a family ({})",
                    ThemeFamily::NAMES.join(", ")
                )
            }
            Self::UnsupportedDrawStyle { series_id } => write!(
                f,
                "the theme's draw style cannot draw series {series_id:?}: use a theme in the \
                 Precise draw style, such as a family, or remove that series"
            ),
            Self::UnknownName { name, names } => write!(
                f,
                "no theme family {name:?}: use one of {}",
                names.join(", ")
            ),
            Self::SubplotIndex(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ThemeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::SubplotIndex(error) => Some(error),
            Self::WrongKind { .. }
            | Self::UnsupportedDrawStyle { .. }
            | Self::UnknownName { .. } => None,
        }
    }
}

/// Which charts of a document take a theme: the base chart, its subplots,
/// or both. A chart is themed with its overlays and the series drawn on
/// it; a series drawn on a chart out of scope keeps its look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThemeScope<'a> {
    /// The base chart and every subplot.
    All,
    /// The base chart alone.
    Base,
    /// The subplots at these indices into [`Config::subplots`] alone,
    /// without the base chart.
    Subplots(&'a [usize]),
    /// The base chart and the subplots at these indices.
    BaseAnd(&'a [usize]),
}

impl ThemeScope<'_> {
    /// Whether the base chart is in scope.
    pub fn includes_base(self) -> bool {
        match self {
            Self::All | Self::Base | Self::BaseAnd(_) => true,
            Self::Subplots(_) => false,
        }
    }

    /// Whether the subplot at `index` is in scope.
    pub fn includes_subplot(self, index: usize) -> bool {
        match self {
            Self::Base => false,
            Self::All => true,
            Self::Subplots(indices) | Self::BaseAnd(indices) => indices.contains(&index),
        }
    }

    /// Whether the chart a series in `layer` is drawn on is in scope: the
    /// base chart for the base layer, an overlay and the annotations, a
    /// subplot for its own layer and its overlays.
    pub fn includes_layer(self, layer: LayerRef) -> bool {
        match layer {
            LayerRef::Subplot(i) | LayerRef::SubplotOverlay(i, _) => self.includes_subplot(i),
            LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => self.includes_base(),
        }
    }
}

fn grid_line(show: bool, color: Color, width: f32, style: LineStylePreset) -> GridLine {
    GridLine {
        show,
        color,
        width,
        style,
    }
}

/// A series' markers: their size, and their opacity when the theme sets
/// one.
fn style_markers(scatter: &mut crate::data_config::DataScatterStyleConfig, lines: &LineTheme) {
    scatter.point_size = lines.marker_size;
    if let Some(opacity) = lines.marker_opacity {
        scatter.point_color.a = opacity;
    }
}

/// The charts one application of a theme writes: a [`ThemeScope`].
/// [`Theme::apply`] writes the charts its scope names; a theme family
/// writes one chart at a time, each with its own member
/// ([`Theme::apply_named`]).
#[derive(Clone, Copy, Debug)]
struct Charts<'a> {
    base: bool,
    subplots: ThemeScope<'a>,
}

impl<'a> Charts<'a> {
    /// The charts `scope` names.
    fn scope(scope: ThemeScope<'a>) -> Self {
        Self {
            base: scope.includes_base(),
            subplots: scope,
        }
    }

    /// The one chart `layer` names: the base chart or a subplot.
    fn one(layer: &'a LayerRef) -> Self {
        match layer {
            LayerRef::Subplot(index) | LayerRef::SubplotOverlay(index, _) => {
                Self::scope(ThemeScope::Subplots(std::slice::from_ref(index)))
            }
            LayerRef::Base | LayerRef::Overlay(_) | LayerRef::Annotations => {
                Self::scope(ThemeScope::Base)
            }
        }
    }

    /// Whether the chart a series in `layer` is drawn on is written.
    fn holds(self, layer: LayerRef) -> bool {
        self.subplots.includes_layer(layer)
    }
}

/// Every index `subplots` names is a subplot of `config`
/// ([`ThemeError::SubplotIndex`] for the first that is not).
fn check_scope(config: &Config, scope: ThemeScope) -> Result<(), ThemeError> {
    let count = config.subplots.len();
    match scope {
        ThemeScope::Subplots(indices) | ThemeScope::BaseAnd(indices) => {
            match indices.iter().find(|&&index| index >= count) {
                Some(&index) => Err(SubplotIndexError { index, count }.into()),
                None => Ok(()),
            }
        }
        ThemeScope::Base | ThemeScope::All => Ok(()),
    }
}

/// The charts `charts` writes: the base chart, then the subplots in scope.
fn charts_in_scope<'a>(config: &Config, charts: Charts<'a>) -> impl Iterator<Item = LayerRef> + 'a {
    chart_layers(config.subplots.len(), charts)
}

/// The charts `charts` writes of a document with `subplots` subplots,
/// without borrowing the document.
fn chart_layers(subplots: usize, charts: Charts) -> impl Iterator<Item = LayerRef> {
    (charts.base.then_some(LayerRef::Base)).into_iter().chain(
        (0..subplots)
            .filter(move |&index| charts.subplots.includes_subplot(index))
            .map(LayerRef::Subplot),
    )
}

/// Whether series `id` is drawn on the chart `layer` names (the base chart
/// or a subplot) or on one of its overlays.
fn drawn_on(config: &Config, layer: LayerRef, id: &str) -> bool {
    match (layer, config.layer_of_series(id)) {
        (LayerRef::Subplot(i), LayerRef::Subplot(j) | LayerRef::SubplotOverlay(j, _)) => i == j,
        (LayerRef::Subplot(_), _) => false,
        (_, LayerRef::Subplot(_) | LayerRef::SubplotOverlay(..)) => false,
        _ => true,
    }
}

/// [`EnergyLevelTheme::continuum_fill`]: the continuum spans of the
/// energy-level series in scope, found by the ids
/// `EnergyLevelSeries::write_continuum` gives them, filled with `fill`.
fn fill_continuum(config: &mut Config, series: &[SeriesConfig], charts: Charts, fill: Color) {
    for item in series {
        let DataRenderType::EnergyLevels(levels) = &item.render_type else {
            continue;
        };
        let layer = config.layer_of_series(&item.series_id);
        if !charts.holds(layer) {
            continue;
        }
        let chart = match layer {
            LayerRef::Subplot(i) | LayerRef::SubplotOverlay(i, _) => &mut config.subplots[i].config,
            _ => &mut *config,
        };
        for annotation in &mut chart.annotations.items {
            if let AnnotationKind::Span { fill: old, .. } = &mut annotation.kind
                && levels.is_continuum_id(&item.series_id, &annotation.id)
            {
                *old = fill;
            }
        }
    }
}

impl Theme {
    /// The theme with its series palette replaced by `cycle`'s colours: a
    /// palette preset ([`ColorCycle::PRESETS`]) on any theme (#357).
    pub fn with_palette(mut self, cycle: ColorCycle) -> Self {
        self.series.palette = cycle.colors().to_vec();
        self
    }

    /// The documented default look of `kind`.
    pub(crate) fn documented(kind: ChartKind) -> Self {
        let config = crate::defaults::config();
        let grid = &config.grid;
        let legend = &config.legend;
        let highlight = crate::defaults::data_selections_config();
        let boxes = crate::defaults::box_plot_style();
        let bars = crate::defaults::category_bar_style();
        let levels = crate::defaults::energy_level_style();
        let feynman = crate::defaults::feynman_style();
        let surface = crate::defaults::surface_style();
        let radar = crate::defaults::radar_series_style();
        let bar = crate::defaults::color_bar_options();
        let vector = crate::data_config::VectorStyle::default();
        let errors = crate::data_config::DataErrorBarStyleConfig::default();
        let contour_labels = crate::data_config::ContourLabelConfig::default();
        Self {
            kind,
            chrome: ChromeTheme {
                background: None,
                plot_background: None,
                draw_style: DrawStyle::Precise,
                axis_preset: AxisPreset::BoxedInward,
                ticks: true,
                ink: config.chart_title.text.color,
                frame_ink: config.bottom_x.line_color,
                label_ink: config.bottom_x.label_style.color,
                legend_ink: None,
                axis_width: config.bottom_x.line_width,
                major_tick_length: config.bottom_x.major_tick_length,
                minor_tick_length: config.bottom_x.minor_tick_length,
                font: String::new(),
                typeface: None,
                title_size: config.chart_title.text.font_size,
                axis_title_size: config.bottom_x.title_option.text.font_size,
                tick_label_size: config.bottom_x.label_style.font_size,
                legend_size: legend.content.font_size,
                grid: GridTheme {
                    major_x: grid_line(
                        grid.show_major_x,
                        grid.major_x_color,
                        grid.major_x_width,
                        grid.major_x_style,
                    ),
                    major_y: grid_line(
                        grid.show_major_y,
                        grid.major_y_color,
                        grid.major_y_width,
                        grid.major_y_style,
                    ),
                    minor_x: grid_line(
                        grid.show_minor_x,
                        grid.minor_x_color,
                        grid.minor_x_width,
                        grid.minor_x_style,
                    ),
                    minor_y: grid_line(
                        grid.show_minor_y,
                        grid.minor_y_color,
                        grid.minor_y_width,
                        grid.minor_y_style,
                    ),
                },
                legend_fill: legend.bg_color,
                legend_border: legend.border_color,
                legend_padding: legend.padding,
                colorbar: ColorBarTheme {
                    border: bar.border_color,
                    border_width: bar.border_width,
                    thickness: bar.thickness_px,
                    length: bar.length_frac,
                    gap: bar.gap_px,
                    ticks: bar.axis.tick.clone(),
                    label_size: bar.axis.label_style.font_size,
                    title_size: bar.axis.title_option.text.font_size,
                },
                highlight: HighlightTheme {
                    color: highlight.highlight_color,
                    outline_width_px: highlight.outline_width_px,
                    point_radius_extra_px: highlight.point_radius_extra_px,
                    contour_width_extra_px: highlight.contour_width_extra_px,
                },
            },
            series: SeriesTheme {
                palette: ColorCycle::Balanced.colors().to_vec(),
                lines: LineTheme {
                    line_width: 1.0,
                    fill_opacity: None,
                    marker_size: 6.0,
                    marker_opacity: None,
                    stem_width: 1.0,
                    stem_opacity: None,
                    error_bar_width: 1.0,
                    error_cap_width: 1.0,
                    error_cap_size: errors.error_bar_cap_size,
                },
                bars: BarTheme {
                    border_color: Color::BLACK,
                    border_width: 1.0,
                    gap: crate::data_config::DataBarStyleConfig::default().gap_px,
                    material: bars.material,
                    corner_radius: bars.corner_radius,
                    texture_strength: bars.texture_strength,
                    gloss: bars.gloss,
                    outline: bars.outline,
                    outline_width: bars.outline_width,
                    outline_color: bars.outline_color,
                    color_by_category: false,
                },
                boxes: BoxTheme {
                    material: boxes.material,
                    gloss: boxes.gloss,
                    ink: boxes.outline_color,
                    outline: boxes.outline,
                    outline_width: boxes.outline_width,
                    median_width: boxes.median_width,
                    whisker_width: boxes.whisker_width,
                    caps: boxes.caps,
                    violin_outline: crate::defaults::violin_style().outline,
                    mean_color: boxes.mean_color,
                    outlier_color: boxes.outlier_color,
                    point_size: crate::defaults::box_points_style().size,
                    point_opacity: None,
                    color_by_category: false,
                },
                fields: FieldTheme {
                    colormap: crate::defaults::color_bar_options().colormap,
                    nan_color: crate::defaults::color_bar_options().nan_color,
                    fill_opacity: None,
                    contour_color: None,
                    contour_width: 1.0,
                    contour_shade: None,
                    contour_label_color: contour_labels.color,
                    contour_label_size: contour_labels.font_size,
                    contour_label_padding: contour_labels.bg_padding_px,
                    contour_label_background: contour_labels.bg_color,
                    unfilled_contour_color: None,
                    unfilled_contour_label_color: None,
                },
                vectors: VectorTheme {
                    width_px: vector.width_px,
                    head_length_px: vector.head_length_px,
                    head_width_px: vector.head_width_px,
                },
                radar: RadarTheme {
                    line_width_px: radar.line_width_px,
                    marker_size_px: radar.marker_size_px,
                    fill_opacity: radar.fill_opacity,
                },
                range_bars: RangeBarTheme {
                    up: None,
                    down: None,
                    total: None,
                    states: Vec::new(),
                    whisker_width: 1.0,
                    connector_color: Color::BLACK,
                    connector_width: 1.0,
                    remaining_opacity: None,
                },
                ternary: TernaryTheme {
                    regions: Vec::new(),
                    region_opacity: crate::defaults::ternary_region_style().opacity,
                    region_outline: None,
                },
                parallel: ParallelTheme {
                    name_size: config.bottom_x.label_style.font_size,
                    label_backdrop: crate::defaults::parallel_options().label_backdrop,
                    line_opacity: None,
                },
                surfaces: SurfaceTheme {
                    material: surface.material,
                    gloss: surface.gloss,
                    wireframe: false,
                    wireframe_color: Color::BLACK,
                    wireframe_width: 1.0,
                },
                energy_levels: EnergyLevelTheme {
                    axis_preset: AxisPreset::Grotrian,
                    level_width: levels.level.width,
                    limit_color: levels.limit.color,
                    limit_width: levels.limit.width,
                    transition_color: levels.transition.color,
                    transition_width: levels.transition.width,
                    head_length: None,
                    head_width: None,
                    band_fill: levels.band.fill,
                    level_labels: None,
                    transition_labels: None,
                    limit_labels: None,
                    band_labels: None,
                    group_headers: None,
                    column_labels: None,
                    continuum_fill: None,
                },
                feynman: FeynmanTheme {
                    axis_preset: AxisPreset::Hidden,
                    width: feynman.width,
                    wave: feynman.wave,
                    coil: feynman.coil,
                    head_length: feynman.head_length,
                    head_width: feynman.head_width,
                    dot_radius: feynman.dot_radius,
                    label_scale: feynman.label_scale,
                    photon: None,
                    gluon: None,
                    boson: None,
                    scalar: None,
                    vertex_labels: None,
                    line_labels: None,
                },
            },
        }
    }

    /// Apply the theme to the charts `scope` names ([`ThemeScope`]: the
    /// base chart, subplots, or both) and their series: the chrome of each
    /// chart and its overlays, and every series drawn on one of those. The legend symbols follow the new series
    /// look. The frame is the chrome's [`AxisPreset`] unless a chart draws
    /// a family with a frame of its own. A theme with a
    /// [`FieldTheme::contour_shade`] then colours every contour level from
    /// its chart's colourbar.
    ///
    /// Refused, changing nothing, when a chart in scope (the base chart or
    /// a subplot) is of another kind than [`Self::kind`] ([`ChartKind::of`]); a
    /// chart with no series yet takes any theme.
    pub fn apply(
        &self,
        config: &mut Config,
        series: &mut [SeriesConfig],
        scope: ThemeScope,
    ) -> Result<(), ThemeError> {
        let charts = Charts::scope(scope);
        self.check_kind(config, series, charts)?;
        self.style_charts(config, series, charts);
        self.finish_charts(config, series, charts);
        Ok(())
    }

    /// The first half of an application: the series drawn on `charts`,
    /// each as the series of its index in `series`, then their colours per
    /// category. Series are styled before the legends, which show their
    /// marks ([`Self::finish_charts`]).
    fn style_charts(&self, config: &Config, series: &mut [SeriesConfig], charts: Charts) {
        for (index, item) in series.iter_mut().enumerate() {
            if charts.holds(config.layer_of_series(&item.series_id)) {
                self.style_series(item, index);
            }
        }
        self.color_categories(config, series, charts);
    }

    /// The second half of an application: the chrome of `charts`, then the
    /// contour levels and continuum fills that read it.
    fn finish_charts(&self, config: &mut Config, series: &mut [SeriesConfig], charts: Charts) {
        self.write_chrome(config, series, charts);
        if let Some(shade) = self.series.fields.contour_shade {
            self.shade_contours(config, series, charts, shade);
        }
        if let Some(fill) = self.series.energy_levels.continuum_fill {
            fill_continuum(config, series, charts, fill);
        }
    }

    /// [`BoxTheme::color_by_category`] and [`BarTheme::color_by_category`]:
    /// on every chart in scope that draws exactly one box plot series, or
    /// exactly one category-bar series, that series' per-category colours
    /// from the palette, in reading order.
    fn color_categories(&self, config: &Config, series: &mut [SeriesConfig], charts: Charts) {
        let palette = &self.series.palette;
        if palette.is_empty() {
            return;
        }
        let boxes = |rt: &DataRenderType| matches!(rt, DataRenderType::BoxPlot(_));
        let bars = |rt: &DataRenderType| matches!(rt, DataRenderType::CategoryBars(_));
        let families: [(bool, &dyn Fn(&DataRenderType) -> bool); 2] = [
            (self.series.boxes.color_by_category, &boxes),
            (self.series.bars.color_by_category, &bars),
        ];
        for layer in charts_in_scope(config, charts) {
            let chart = match layer {
                LayerRef::Subplot(i) => &config.subplots[i].config,
                _ => config,
            };
            let horizontal =
                config.bar_groups_of(layer).direction == CategoryBarDirection::Horizontal;
            let axis = if horizontal {
                &chart.left_y
            } else {
                &chart.bottom_x
            };
            let Some(categories) = &axis.categories else {
                continue;
            };
            // The first category of a vertical axis is the bottom row.
            let reversed = horizontal != axis.inverted;
            for (enabled, family) in families {
                let mut drawn = series.iter_mut().filter(|item| {
                    family(&item.render_type) && drawn_on(config, layer, &item.series_id)
                });
                let (Some(item), None, true) = (drawn.next(), drawn.next(), enabled) else {
                    continue;
                };
                for (index, category) in categories.iter().enumerate() {
                    let place = if reversed {
                        categories.len() - 1 - index
                    } else {
                        index
                    };
                    let color = Some(palette[place % palette.len()]);
                    match &mut item.render_type {
                        DataRenderType::BoxPlot(BoxSeries { overrides, .. }) => {
                            let overrides = overrides.get_or_insert_with(Vec::new);
                            match overrides
                                .iter_mut()
                                .find(|o| o.target.category_id == category.id)
                            {
                                Some(o) => o.color = color,
                                None => overrides.push(BoxPlotOverride {
                                    color,
                                    ..BoxPlotOverride::new(BoxPlotTarget::new(
                                        category.id.as_str(),
                                        item.series_id.as_str(),
                                    ))
                                }),
                            }
                        }
                        DataRenderType::CategoryBars(CategoryBarSeries { overrides, .. }) => {
                            let overrides = overrides.get_or_insert_with(Vec::new);
                            match overrides
                                .iter_mut()
                                .find(|o| o.target.category_id == category.id)
                            {
                                Some(o) => o.color = color,
                                None => overrides.push(CategoryBarOverride {
                                    color,
                                    ..CategoryBarOverride::new(CategoryBarTarget::new(
                                        category.id.as_str(),
                                        item.series_id.as_str(),
                                    ))
                                }),
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// [`FieldTheme::contour_shade`]: every contour level of the series in
    /// scope in its colourbar's colour at that level, shaded by `shade`.
    /// The colourbar already carries the theme's map.
    fn shade_contours(
        &self,
        config: &Config,
        series: &mut [SeriesConfig],
        charts: Charts,
        shade: f32,
    ) {
        for item in series {
            let layer = config.layer_of_series(&item.series_id);
            if !charts.holds(layer) {
                continue;
            }
            let chart = match layer {
                LayerRef::Subplot(i) | LayerRef::SubplotOverlay(i, _) => &config.subplots[i].config,
                _ => config,
            };
            let contour = match &mut item.render_type {
                DataRenderType::Field(FieldSeries { contour, .. }) => contour.as_mut(),
                DataRenderType::TriMesh(mesh) => mesh.contour.as_mut(),
                _ => None,
            };
            if let (Some(bar), Some(contour)) = (&chart.colorbar, contour) {
                contour.per_level_color = Some(
                    contour
                        .levels
                        .iter()
                        .map(|level| {
                            let color = bar.color_for_z(*level);
                            Color::new(color.r * shade, color.g * shade, color.b * shade, color.a)
                        })
                        .collect(),
                );
            }
        }
    }

    /// Apply the chrome alone, to a chart whose series are styled elsewhere
    /// ([`Self::style_series`]). The legend symbols follow `series`. Refused
    /// as [`Self::apply`] is.
    pub fn apply_chrome(
        &self,
        config: &mut Config,
        series: &[SeriesConfig],
        scope: ThemeScope,
    ) -> Result<(), ThemeError> {
        let charts = Charts::scope(scope);
        self.check_kind(config, series, charts)?;
        self.write_chrome(config, series, charts);
        Ok(())
    }

    /// Whether every chart in scope takes a theme of [`Self::kind`].
    fn check_kind(
        &self,
        config: &Config,
        series: &[SeriesConfig],
        charts: Charts,
    ) -> Result<(), ThemeError> {
        check_scope(config, charts.subplots)?;
        for layer in charts_in_scope(config, charts) {
            if let Some(chart) = ChartKind::of(config, series, layer)
                && chart != self.kind
            {
                return Err(ThemeError::WrongKind {
                    theme: self.kind,
                    chart,
                    layer,
                });
            }
        }
        Ok(())
    }

    /// The chrome of the charts `charts` names and their overlays.
    fn write_chrome(&self, config: &mut Config, series: &[SeriesConfig], charts: Charts) {
        if charts.base {
            let preset = self.frame_for(config, series, LayerRef::Base);
            self.apply_chart_chrome(config, preset, series);
        }
        for index in 0..config.subplots.len() {
            if !charts.subplots.includes_subplot(index) {
                continue;
            }
            let preset = self.frame_for(config, series, LayerRef::Subplot(index));
            let subplot = &mut config.subplots[index].config;
            self.apply_chart_chrome(subplot, preset, series);
        }
    }

    /// Style one series as the `index`-th of its chart: the palette colour,
    /// then its family's widths, sizes and materials. Ids, columns, labels
    /// and the series' structure stay, and so do a contour's per-level
    /// colours, which need the chart's colourbar ([`Self::apply`]).
    pub fn style_series(&self, series: &mut SeriesConfig, index: usize) {
        let palette = &self.series.palette;
        if !palette.is_empty() {
            crate::preset::recolor_series(series, palette[index % palette.len()]);
        }
        let theme = &self.series;
        let lines = &theme.lines;
        series.for_each_line(|line| {
            line.line_width = lines.line_width;
            if let (Some(opacity), Some(_)) = (lines.fill_opacity, &line.fill) {
                line.fill_color = Some(Color {
                    a: line.line_color.a * opacity,
                    ..line.line_color
                });
            }
        });
        match &mut series.render_type {
            DataRenderType::Xy(xy) => {
                if let Some(scatter) = &mut xy.scatter {
                    style_markers(scatter, lines);
                }
                if let Some(stem) = &mut xy.stem {
                    stem.width = lines.stem_width;
                    if let Some(opacity) = lines.stem_opacity {
                        stem.color.a = opacity;
                    }
                }
                if let Some(errors) = &mut xy.errors {
                    errors.style.error_bar_width = lines.error_bar_width;
                    errors.style.cap_width = lines.error_cap_width;
                    errors.style.error_bar_cap_size = lines.error_cap_size;
                }
            }
            DataRenderType::Ternary(TernarySeries {
                scatter,
                line,
                region,
                ..
            }) => {
                if let Some(scatter) = scatter {
                    style_markers(scatter, lines);
                }
                if let Some(region) = region {
                    let ternary = &theme.ternary;
                    if !ternary.regions.is_empty() {
                        region.color = ternary.regions[index % ternary.regions.len()];
                    }
                    region.opacity = ternary.region_opacity;
                    if let (Some((color, width)), Some(line)) = (ternary.region_outline, line) {
                        line.line_color = color;
                        line.line_width = width;
                    }
                }
            }
            DataRenderType::Histogram(HistogramSeries { bar }) => {
                bar.border_color = theme.bars.border_color;
                bar.border_width = theme.bars.border_width;
                bar.gap_px = theme.bars.gap;
            }
            DataRenderType::CategoryBars(CategoryBarSeries { style, .. })
            | DataRenderType::RangeBars(RangeBarSeries { style, .. }) => {
                style.material = theme.bars.material;
                style.corner_radius = theme.bars.corner_radius;
                style.texture_strength = theme.bars.texture_strength;
                style.gloss = theme.bars.gloss;
                style.outline = theme.bars.outline;
                style.outline_width = theme.bars.outline_width;
                style.outline_color = theme.bars.outline_color;
            }
            DataRenderType::BoxPlot(BoxSeries {
                style,
                violin,
                points,
                ..
            }) => {
                let boxes = &theme.boxes;
                style.material = boxes.material;
                style.gloss = boxes.gloss;
                style.outline = boxes.outline;
                style.outline_width = boxes.outline_width;
                style.outline_color = boxes.ink;
                style.median_width = boxes.median_width;
                style.median_color = boxes.ink;
                style.whisker_width = boxes.whisker_width;
                style.whisker_color = boxes.ink;
                style.caps = boxes.caps;
                style.mean_color = boxes.mean_color;
                style.outlier_color = boxes.outlier_color;
                if let Some(Violin { body, .. }) = violin {
                    let half = |half: &mut ViolinHalf| {
                        half.style.outline = boxes.violin_outline;
                        half.style.outline_width = boxes.outline_width;
                        half.style.outline_color = boxes.ink;
                    };
                    // A half with a fill of its own is recoloured, as the
                    // series is; of two such halves, two conditions side
                    // by side, the high one takes the next colour.
                    let own = |half: &mut ViolinHalf, index: usize| {
                        if let (Some(fill), false) = (&mut half.style.fill, palette.is_empty()) {
                            *fill = palette[index % palette.len()];
                        }
                    };
                    match body {
                        ViolinBody::Symmetric(one) => {
                            half(one);
                            own(one, index);
                        }
                        ViolinBody::Split { low, high } => {
                            let next = index + usize::from(low.is_some());
                            if let Some(low) = low {
                                half(low);
                                own(low, index);
                            }
                            if let Some(high) = high {
                                half(high);
                                own(high, next);
                            }
                        }
                    }
                }
                if let Some(BoxPoints { style, .. }) = points {
                    style.color = boxes.ink;
                    if let Some(opacity) = boxes.point_opacity {
                        style.color.a = opacity;
                    }
                    style.size = boxes.point_size;
                }
            }
            DataRenderType::Field(FieldSeries {
                fill,
                contour,
                surface,
                ..
            }) => {
                self.style_field(fill.as_mut(), contour.as_mut(), surface);
            }
            DataRenderType::TriMesh(mesh) => {
                self.style_field(mesh.fill.as_mut(), mesh.contour.as_mut(), &mut mesh.surface);
            }
            DataRenderType::Vector(VectorSeries { style, .. }) => {
                style.width_px = theme.vectors.width_px;
                style.head_length_px = theme.vectors.head_length_px;
                style.head_width_px = theme.vectors.head_width_px;
            }
            DataRenderType::Radar(RadarPolygonSeries { style, .. }) => {
                let radar = &theme.radar;
                if radar.line_width_px.is_some() {
                    style.line_width_px = radar.line_width_px;
                }
                if radar.marker_size_px.is_some() {
                    style.marker_size_px = radar.marker_size_px;
                }
                if radar.fill_opacity.is_some() {
                    style.fill_opacity = radar.fill_opacity;
                }
            }
            DataRenderType::EnergyLevels(levels) => {
                let energy = &theme.energy_levels;
                let style = &mut levels.style;
                style.level.width = energy.level_width;
                style.limit.color = energy.limit_color;
                style.limit.width = energy.limit_width;
                style.transition.color = energy.transition_color;
                style.transition.width = energy.transition_width;
                if let Some(length) = energy.head_length {
                    style.transition.head_length = length;
                }
                if let Some(width) = energy.head_width {
                    style.transition.head_width = width;
                }
                style.band.fill = energy.band_fill;
                if let (Some(look), Some(labels)) =
                    (energy.transition_labels, &mut style.wavelength_labels)
                {
                    self.style_text(&mut labels.text, TextRole::Text, look.color, look.size);
                }
                let texts = (levels.levels.iter_mut())
                    .filter_map(|level| level.label.as_mut())
                    .map(|text| (text, energy.level_labels))
                    .chain(
                        (levels.transitions.iter_mut())
                            .filter_map(|line| line.label.as_mut())
                            .map(|text| (text, energy.transition_labels)),
                    )
                    .chain(
                        (levels.limits.iter_mut())
                            .filter_map(|limit| limit.label.as_mut())
                            .map(|text| (text, energy.limit_labels)),
                    )
                    .chain(
                        (levels.bands.iter_mut())
                            .filter_map(|band| band.label.as_mut())
                            .map(|text| (text, energy.band_labels)),
                    );
                for (text, look) in texts {
                    if let Some(look) = look {
                        self.style_text(text, TextRole::Text, look.color, look.size);
                    }
                }
            }
            // A theme has no polygon look of its own yet: the palette's
            // colour (above) is the series colour (#650).
            DataRenderType::Polygons(_) | DataRenderType::Fish(_) => {}
            // A theme has no edge look of its own yet: the palette's colour
            // is the series colour (#669).
            DataRenderType::Edges(_) => {}
            DataRenderType::Feynman(diagram) => {
                let feynman = &theme.feynman;
                let style = &mut diagram.style;
                style.width = feynman.width;
                style.wave = feynman.wave;
                style.coil = feynman.coil;
                style.head_length = feynman.head_length;
                style.head_width = feynman.head_width;
                style.dot_radius = feynman.dot_radius;
                style.label_scale = feynman.label_scale;
                if let Some(look) = feynman.vertex_labels {
                    for label in (diagram.vertices.iter_mut()).filter_map(|v| v.label.as_mut()) {
                        self.style_text(label, TextRole::Text, look.color, look.size);
                    }
                }
                for line in &mut diagram.propagators {
                    let own = match line.particle {
                        ParticleLine::Photon | ParticleLine::Graviton => feynman.photon,
                        ParticleLine::Gluon => feynman.gluon,
                        ParticleLine::ChargedBoson => feynman.boson,
                        ParticleLine::Scalar | ParticleLine::ChargedScalar => feynman.scalar,
                        ParticleLine::Plain
                        | ParticleLine::Fermion
                        | ParticleLine::AntiFermion
                        | ParticleLine::Ghost
                        | ParticleLine::Majorana
                        | ParticleLine::DoubleLine => None,
                    };
                    if own.is_some() {
                        line.color = own;
                    }
                    if let Some(look) = feynman.line_labels {
                        let momentum = line.momentum.as_mut().map(|arrow| &mut arrow.label);
                        for label in line.label.as_mut().into_iter().chain(momentum) {
                            self.style_text(label, TextRole::Text, look.color, look.size);
                        }
                    }
                }
            }
            // The line width is set above; a streamline's arrowheads keep
            // their size, which follows its spacing.
            // The rows' opacity in their colour (#357); a row coloured
            // through the colour column takes the map's alpha.
            DataRenderType::Parallel(ParallelSeries { line, .. }) => {
                if let Some(opacity) = theme.parallel.line_opacity {
                    line.line_color.a = opacity;
                }
            }
            DataRenderType::Streamlines(_)
            | DataRenderType::MonotonicLine(_)
            | DataRenderType::RgbImage(_)
            // A channel image's colours are its channels' (#662).
            | DataRenderType::ChannelImage(_)
            // A molecule's colours come from its elements, ids or values.
            | DataRenderType::Molecule(_)
            // A cartoon's colours come from its structure, ids or values.
            | DataRenderType::Cartoon(_)
            // A tree's edges take the line theme through its line (#646).
            | DataRenderType::Tree(_)
            // A tile matrix's colours are its glyph table's (#648).
            | DataRenderType::TileMatrix(_)
            | DataRenderType::RangeLinks(_)
            // A ribbon keeps its own colour and width (#649).
            | DataRenderType::Ribbon(_) => {}
        }
        if let DataRenderType::RangeBars(RangeBarSeries {
            whiskers,
            color_by,
            progress,
            connector,
            ..
        }) = &mut series.render_type
        {
            let range = &theme.range_bars;
            match color_by {
                RangeColor::Single => {}
                RangeColor::Direction { up, down, total } => {
                    if let Some(color) = range.up {
                        *up = color;
                    }
                    if let Some(color) = range.down {
                        *down = color;
                    }
                    if let (Some(color), Some(total)) = (range.total, total) {
                        total.color = color;
                    }
                }
                RangeColor::State { styles, .. } => {
                    if !range.states.is_empty() {
                        for (k, style) in styles.iter_mut().enumerate() {
                            style.color = range.states[k % range.states.len()];
                        }
                    }
                }
                // One colour per row: the rows take the palette.
                RangeColor::ByRow { colors } => {
                    if !theme.palette.is_empty() {
                        colors.clone_from(&theme.palette);
                    }
                }
            }
            if let (Some(opacity), Some(progress)) = (range.remaining_opacity, progress) {
                progress.remaining_opacity = opacity;
            }
            if let Some(whiskers) = whiskers {
                whiskers.width = range.whisker_width;
            }
            if let Some(connector) = connector {
                connector.color = range.connector_color;
                connector.width = range.connector_width;
            }
        }
    }

    /// A field's or mesh's fill, contour lines and labels, and surface.
    fn style_field(
        &self,
        fill: Option<&mut crate::data_config::FieldFillConfig>,
        contour: Option<&mut crate::data_config::ContourConfig>,
        surface: &mut Option<crate::view3d::SurfaceStyle>,
    ) {
        let fields = &self.series.fields;
        let surfaces = &self.series.surfaces;
        // A 3D chart draws every filled field and mesh as a surface, so its
        // theme decides the wireframe; a series without a surface look
        // gets one unless the theme's is the documented default it draws
        // with anyway.
        if self.kind == ChartKind::Surface3d && fill.is_some() {
            let documented = crate::defaults::surface_style();
            let default_look = surfaces.material == documented.material
                && surfaces.gloss == documented.gloss
                && !surfaces.wireframe;
            if surface.is_some() || !default_look {
                let surface = surface.get_or_insert(documented);
                match (surfaces.wireframe, &surface.wireframe) {
                    (true, None) => surface.wireframe = Some(Default::default()),
                    (false, Some(_)) => surface.wireframe = None,
                    _ => {}
                }
            }
        }
        // Lines without a fill under them sit on the plot background, so
        // they take the theme's ink for that (#357).
        let unfilled = fill.is_none();
        if let (Some(opacity), Some(fill)) = (fields.fill_opacity, fill) {
            fill.opacity = opacity;
        }
        if let Some(contour) = contour {
            let line_color = match fields.unfilled_contour_color {
                Some(color) if unfilled => Some(color),
                _ => fields.contour_color,
            };
            if let Some(color) = line_color {
                contour.line.line_color = color;
            }
            contour.line.line_width = fields.contour_width;
            if let Some(labels) = &mut contour.labels {
                labels.color = match fields.unfilled_contour_label_color {
                    Some(color) if unfilled => color,
                    _ => fields.contour_label_color,
                };
                labels.font_size = fields.contour_label_size;
                labels.bg_color = fields.contour_label_background;
                labels.bg_padding_px = fields.contour_label_padding;
            }
        }
        if let Some(surface) = surface {
            surface.material = surfaces.material;
            surface.gloss = surfaces.gloss;
            if let Some(wireframe) = &mut surface.wireframe {
                wireframe.color = surfaces.wireframe_color;
                wireframe.width = surfaces.wireframe_width;
            }
        }
    }

    /// The frame of the chart `layer` names: a family's own frame when the
    /// chart draws one, the chrome's otherwise.
    fn frame_for(&self, config: &Config, series: &[SeriesConfig], layer: LayerRef) -> AxisPreset {
        self.family_frame(config, series, layer)
            .unwrap_or(self.chrome.axis_preset)
    }

    /// The frame of a family that draws one of its own, when the chart
    /// `layer` names draws it: the first Feynman or energy-level series
    /// drawn there decides (`series.feynman.axis_preset`,
    /// `series.energy_levels.axis_preset`). `None` for every other chart.
    /// Shared by [`Self::apply`] and [`crate::default::config_for_series`].
    pub(crate) fn family_frame(
        &self,
        config: &Config,
        series: &[SeriesConfig],
        layer: LayerRef,
    ) -> Option<AxisPreset> {
        let on_layer = |item: &&SeriesConfig| drawn_on(config, layer, &item.series_id);
        series
            .iter()
            .filter(on_layer)
            .find_map(|item| match item.render_type {
                DataRenderType::Feynman(_) => Some(self.series.feynman.axis_preset),
                DataRenderType::EnergyLevels(_) => Some(self.series.energy_levels.axis_preset),
                _ => None,
            })
    }
}

/// Whether a chart of `series` is a timeline (#357): it draws a range link
/// series, the dependencies of a Gantt chart. Such a
/// chart takes the timeline frame
/// ([`crate::default::default_timeline_config`]) by default, as a Feynman
/// or energy-level chart takes its family's ([`Theme::family_frame`]).
/// Read by [`crate::default::config_for_series`].
pub(crate) fn draws_timeline(series: &[SeriesConfig]) -> bool {
    series
        .iter()
        .any(|item| matches!(item.render_type, DataRenderType::RangeLinks(_)))
}

impl Theme {
    /// The chrome of one chart: its own axes, titles, grid, legend,
    /// colourbar and highlight, and its overlays' axes and legends.
    fn apply_chart_chrome(&self, config: &mut Config, preset: AxisPreset, series: &[SeriesConfig]) {
        let chrome = &self.chrome;
        config.background = chrome.background;
        config.plot_background = chrome.plot_background;
        config.draw_style = chrome.draw_style;
        // The theme keeps the axis breaks, which the Grotrian frame would
        // size.
        let breaks = config.left_y.breaks.take();
        config.apply_axis_preset(preset);
        config.left_y.breaks = breaks;
        if !chrome.ticks {
            let overlays = (config.overlays.iter_mut())
                .flat_map(|overlay| [&mut overlay.x_axis, &mut overlay.y_axis]);
            for axis in [
                &mut config.top_x,
                &mut config.bottom_x,
                &mut config.left_y,
                &mut config.right_y,
            ]
            .into_iter()
            .chain(overlays)
            {
                axis.tick = TickVisibility::None;
            }
        }
        // A ternary chart's third component and a 3D chart's height are read
        // on `right_y`: a data axis, framed as the labelled sides are.
        if config.ternary().is_some() || config.view_3d().is_some() {
            let right = &mut config.right_y;
            right.line_visible = config.left_y.line_visible;
            right.tick = config.left_y.tick.clone();
            right.label_style.label_visible = config.left_y.label_style.label_visible;
        }
        for axis in [
            &mut config.top_x,
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            self.style_axis(axis);
        }
        // A parallel chart reads its values on the parallel axes, drawn in
        // `left_y`'s style; `bottom_x` only names them. It is framed as
        // the unlabelled sides are, so an open frame draws no line under
        // the names.
        if config.parallel().is_some() {
            let names = &mut config.bottom_x;
            names.line_visible = config.top_x.line_visible;
            names.tick = config.top_x.tick.clone();
            names.label_style.font_size = self.series.parallel.name_size;
            if let Some(parallel) = config.parallel_mut() {
                parallel.label_backdrop = self.series.parallel.label_backdrop;
            }
        }
        // An energy-level chart names its term columns on `bottom_x`.
        if self.kind == ChartKind::EnergyLevels {
            let energy = &self.series.energy_levels;
            if let Some(look) = energy.column_labels {
                let columns = config
                    .bottom_x
                    .categories
                    .as_mut()
                    .map(std::sync::Arc::make_mut)
                    .into_iter()
                    .flatten();
                for label in columns.filter_map(|column| column.rich_label.as_mut()) {
                    self.style_text(label, TextRole::Heading, look.color, look.size);
                }
            }
            if let (Some(look), Some(groups)) =
                (energy.group_headers, &mut config.bottom_x.category_groups)
            {
                for group in &mut groups.groups {
                    self.style_text(&mut group.label, TextRole::Heading, look.color, look.size);
                }
            }
        }
        self.style_text(
            &mut config.chart_title.text,
            TextRole::Title,
            chrome.ink,
            chrome.title_size,
        );
        self.style_grid(&mut config.grid);
        if self.kind == ChartKind::RangeBars {
            hide_category_grid(config);
        }
        let colormap = match &mut config.colorbar {
            Some(bar) => {
                bar.colormap = self.series.fields.colormap.clone();
                bar.nan_color = self.series.fields.nan_color;
                let look = &chrome.colorbar;
                bar.border_color = look.border;
                bar.border_width = look.border_width;
                bar.thickness_px = look.thickness;
                bar.length_frac = look.length;
                bar.gap_px = look.gap;
                self.style_axis_look(&mut bar.axis);
                bar.axis.tick = look.ticks.clone();
                bar.axis.label_style.font_size = look.label_size;
                bar.axis.title_option.text.font_size = look.title_size;
                Some(bar.colormap.clone())
            }
            None => None,
        };
        self.style_legend(&mut config.legend, series, colormap.as_ref());
        for overlay in &mut config.overlays {
            self.style_axis(&mut overlay.y_axis);
            self.style_axis(&mut overlay.x_axis);
            if let Some(legend) = &mut overlay.legend {
                self.style_legend(legend, series, colormap.as_ref());
            }
        }
        self.style_highlight(&mut config.picked_data);
    }

    /// An axis's look and its frame-independent parts.
    fn style_axis(&self, axis: &mut AxisOptions) {
        self.style_axis_look(axis);
        axis.major_tick_length = self.chrome.major_tick_length;
        axis.minor_tick_length = self.chrome.minor_tick_length;
    }

    /// Colours, widths and text of an axis; which parts are drawn stays.
    fn style_axis_look(&self, axis: &mut AxisOptions) {
        let chrome = &self.chrome;
        axis.line_color = chrome.frame_ink;
        axis.line_width = chrome.axis_width;
        axis.label_style.color = chrome.label_ink;
        axis.label_style.font_size = chrome.tick_label_size;
        axis.label_style
            .label_font
            .clone_from(self.family(TextRole::TickLabels));
        self.style_text(
            &mut axis.title_option.text,
            TextRole::Text,
            chrome.ink,
            chrome.axis_title_size,
        );
    }

    /// The colour, size and face of a text in `role`; its segments stay.
    fn style_text(&self, text: &mut RichText, role: TextRole, color: Color, size: f32) {
        text.color = color;
        text.font_size = size;
        text.font.clone_from(self.family(role));
    }

    /// The font family of the chrome texts in `role`: the
    /// [`ChromeTheme::typeface`]'s for that role, otherwise
    /// [`ChromeTheme::font`].
    fn family(&self, role: TextRole) -> &String {
        let chrome = &self.chrome;
        match (&chrome.typeface, role) {
            (None, _) => &chrome.font,
            (Some(face), TextRole::Title) => &face.title,
            (Some(face), TextRole::Heading) => &face.heading,
            (Some(face), TextRole::Text) => &face.text,
            (Some(face), TextRole::TickLabels) => &face.tick_labels,
        }
    }

    fn style_grid(&self, grid: &mut GridOptions) {
        let GridTheme {
            major_x,
            major_y,
            minor_x,
            minor_y,
        } = &self.chrome.grid;
        (
            grid.show_major_x,
            grid.major_x_color,
            grid.major_x_width,
            grid.major_x_style,
        ) = (major_x.show, major_x.color, major_x.width, major_x.style);
        (
            grid.show_major_y,
            grid.major_y_color,
            grid.major_y_width,
            grid.major_y_style,
        ) = (major_y.show, major_y.color, major_y.width, major_y.style);
        (
            grid.show_minor_x,
            grid.minor_x_color,
            grid.minor_x_width,
            grid.minor_x_style,
        ) = (minor_x.show, minor_x.color, minor_x.width, minor_x.style);
        (
            grid.show_minor_y,
            grid.minor_y_color,
            grid.minor_y_width,
            grid.minor_y_style,
        ) = (minor_y.show, minor_y.color, minor_y.width, minor_y.style);
    }

    /// The legend box and text look, and each entry's symbol redrawn from
    /// its series; the entries' text, the corner and the offsets stay.
    fn style_legend(
        &self,
        legend: &mut Legend,
        series: &[SeriesConfig],
        colormap: Option<&ColorMap>,
    ) {
        let chrome = &self.chrome;
        legend.bg_color = chrome.legend_fill;
        legend.border_color = chrome.legend_border;
        legend.padding = chrome.legend_padding;
        let ink = chrome.legend_ink.unwrap_or(chrome.label_ink);
        self.style_text(&mut legend.content, TextRole::Text, ink, chrome.legend_size);
        crate::legend::update_legend_symbols_preserving_text(&mut legend.content, series, colormap);
    }

    /// The highlight look of the chart's selection. A chart without one
    /// gets an empty selection carrying the look, unless the look is the
    /// documented default a first selection takes anyway.
    fn style_highlight(&self, picked: &mut Option<DataSelectionsConfig>) {
        let look = &self.chrome.highlight;
        let documented = crate::defaults::data_selections_config();
        let default_look = HighlightTheme {
            color: documented.highlight_color,
            outline_width_px: documented.outline_width_px,
            point_radius_extra_px: documented.point_radius_extra_px,
            contour_width_extra_px: documented.contour_width_extra_px,
        };
        let selection = match picked {
            Some(selection) => selection,
            None if *look == default_look => return,
            None => picked.insert(documented),
        };
        selection.highlight_color = look.color;
        selection.outline_width_px = look.outline_width_px;
        selection.point_radius_extra_px = look.point_radius_extra_px;
        selection.contour_width_extra_px = look.contour_width_extra_px;
    }
}

impl RadialTheme {
    /// The theme with its palette replaced by `cycle`'s colours: a palette
    /// preset ([`ColorCycle::PRESETS`]) on the top-level slices (#357).
    pub fn with_palette(mut self, cycle: ColorCycle) -> Self {
        self.palette = cycle.colors().to_vec();
        self
    }

    /// The documented default look.
    pub(crate) fn documented() -> Self {
        let radial = crate::defaults::radial_chart();
        let style = &radial.style;
        Self {
            palette: Vec::new(),
            child_tint: None,
            background: radial.background,
            label_color: radial.label_color,
            font_size: radial.font_size,
            // A plain radial title is half as large again as the labels.
            title_size: radial.font_size * 1.5,
            typeface: None,
            material: style.material,
            gloss: style.gloss,
            roughness: style.roughness,
            texture_strength: style.texture_strength,
            texture_scale: style.texture_scale,
            shadow: style.shadow,
            tilt_degrees: style.tilt_degrees,
            depth: style.depth,
            bevel: style.bevel,
            gap_degrees: style.gap_degrees,
            inner_corner: style.inner_corner,
            outer_corner: style.outer_corner,
            outline: style.outline,
        }
    }

    /// Apply the theme to a radial chart: its background, label look,
    /// material, view, slice shape, outline and title, the palette on its
    /// top-level slices and [`Self::child_tint`] on the slices below them.
    /// Values, labels, the slice structure and the kind stay, and so does
    /// the font family unless the theme has a [`Self::typeface`]. A
    /// sunburst stays flat: its rings share one centre only without
    /// a tilt or a depth (`RuleKind::SunburstTilt`), so it takes the rest of
    /// a tilted theme and keeps its top view.
    pub fn apply(&self, chart: &mut RadialChart) {
        let flat = chart.is_sunburst();
        chart.background = self.background;
        chart.label_color = self.label_color;
        chart.font_size = self.font_size;
        let style = &mut chart.style;
        style.material = self.material;
        style.gloss = self.gloss;
        style.roughness = self.roughness;
        style.texture_strength = self.texture_strength;
        style.texture_scale = self.texture_scale;
        style.shadow = self.shadow;
        style.tilt_degrees = if flat { 0.0 } else { self.tilt_degrees };
        style.depth = if flat { 0.0 } else { self.depth };
        style.bevel = self.bevel;
        style.gap_degrees = self.gap_degrees;
        style.inner_corner = self.inner_corner;
        style.outer_corner = self.outer_corner;
        style.outline = self.outline;
        if !self.palette.is_empty() {
            for (index, slice) in chart.slices.iter_mut().enumerate() {
                slice.color = self.palette[index % self.palette.len()];
            }
        }
        if let Some(tint) = self.child_tint {
            for slice in &mut chart.slices {
                self.tint_children(&mut slice.children, slice.color, tint);
            }
            if let Some(split) = &mut chart.split
                && let Some(parent) = chart.slices.get(split.slice_index)
            {
                self.tint_children(&mut split.children, parent.color, tint);
            }
        }
        if let Some(face) = &self.typeface {
            chart.font_family.clone_from(&face.text);
        }
        if let Some(title) = &mut chart.chart_title {
            title.text.color = self.label_color;
            title.text.font_size = self.title_size;
            if let Some(face) = &self.typeface {
                title.text.font.clone_from(&face.title);
            }
        }
    }

    /// [`Self::child_tint`]: each of `children` in `parent`'s colour moved
    /// towards the background, and its own children after it.
    fn tint_children(&self, children: &mut [RadialSlice], parent: Color, tint: f32) {
        let mut keep = 1.0;
        for child in children {
            keep *= 1.0 - tint;
            let mix = |from: f32, to: f32| to + (from - to) * keep;
            child.color = Color::new(
                mix(parent.r, self.background.r),
                mix(parent.g, self.background.g),
                mix(parent.b, self.background.b),
                parent.a,
            );
            self.tint_children(&mut child.children, child.color, tint);
        }
    }
}

/// The role of a chrome text, which picks its family from a
/// [`Typeface`].
#[derive(Clone, Copy)]
enum TextRole {
    Title,
    Heading,
    Text,
    TickLabels,
}

/// A range bar chart's gridlines along a categorical position axis are
/// off: they would run through the bars' middles (a timeline's rows, a
/// waterfall's steps). The value axis keeps its gridlines.
fn hide_category_grid(config: &mut Config) {
    let horizontal = config.effective_bar_groups().direction == CategoryBarDirection::Horizontal;
    let grid = &mut config.grid;
    if horizontal && config.left_y.categories.is_some() {
        grid.show_major_y = false;
        grid.show_minor_y = false;
    } else if !horizontal && config.bottom_x.categories.is_some() {
        grid.show_major_x = false;
        grid.show_minor_x = false;
    }
}

#[cfg(test)]
mod tests;

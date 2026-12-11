//! Chart styles that follow egui's visuals, or figgy's named themes.

use renderer::theme::{ChartKind, ChromeTheme, Theme, ThemeFamily, ThemeScope};
use renderer::{Color, Config, LayerRef, SeriesConfig};

use crate::Error;

/// The colours and text size [`FiggyStyle::from_visuals`] reads from
/// [`egui::Visuals`]. Sizes are in egui points; the widget writes them in
/// the document's physical pixels (`points × pixels_per_point`).
#[derive(Clone, Debug, PartialEq)]
pub struct VisualsStyle {
    /// The chart background: the panel fill.
    pub background: egui::Color32,
    /// The plot background: the panel fill too, so the chart sits flat in
    /// the panel.
    pub plot_background: egui::Color32,
    /// Titles, tick labels and legend text.
    pub text: egui::Color32,
    /// Axis lines and ticks.
    pub axis: egui::Color32,
    /// Major grid lines.
    pub grid: egui::Color32,
    /// Minor grid lines.
    pub minor_grid: egui::Color32,
    /// The legend's fill.
    pub legend_fill: egui::Color32,
    /// The body text size, in points: tick labels and the legend. Titles
    /// are drawn larger.
    pub font_size: f32,
}

impl VisualsStyle {
    /// The style with another body text size, in points.
    pub fn with_font_size(self, font_size: f32) -> Self {
        Self { font_size, ..self }
    }
}

/// How a plot is styled: following egui's visuals, or one of figgy's theme
/// families.
///
/// A plot applies its style once, and again whenever the style or the
/// display's `pixels_per_point` changes, by writing the chart's document
/// (configuration only; data is untouched, rule 2). Pass the current visuals
/// every frame, and a theme switch restyles the plot:
///
/// ```no_run
/// # fn ui(ui: &mut egui::Ui, xs: &[f64], ys: &[f64]) {
/// use egui_figure::{FiggyStyle, Line, Plot};
/// Plot::new("styled")
///     .style(FiggyStyle::from_style(&ui.ctx().global_style()))
///     .show(ui, |plot_ui| plot_ui.line(Line::new("y", xs, ys)));
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FiggyStyle {
    /// Colours and text size from egui's visuals, over a palette derived
    /// for the panel's background ([`Theme::dashboard_on`]). Writes the
    /// chart's chrome only: series colours stay as the host set them.
    Visuals(VisualsStyle),
    /// A figgy theme family's member for the chart's kind: chrome and
    /// series.
    Named(ThemeFamily),
}

/// The body text size egui uses by default, in points.
const DEFAULT_FONT_SIZE: f32 = 12.5;

impl VisualsStyle {
    /// The colours of `visuals` and egui's default body text size.
    pub(crate) fn of(visuals: &egui::Visuals) -> Self {
        let widgets = &visuals.widgets.noninteractive;
        Self {
            background: visuals.panel_fill,
            plot_background: visuals.panel_fill,
            text: visuals.text_color(),
            axis: widgets.fg_stroke.color,
            grid: widgets.bg_stroke.color,
            minor_grid: visuals.faint_bg_color,
            legend_fill: visuals.window_fill,
            font_size: DEFAULT_FONT_SIZE,
        }
    }

    /// Writes these colours into the chrome of a plot the host gave no
    /// style: texts, axis lines and ticks, grid and legend. Sizes, faces,
    /// backgrounds, layout and every series stay as the document has them,
    /// so only the chrome's ink follows egui's dark or light mode.
    pub(crate) fn write_ink(&self, config: &mut Config) {
        let text = color(self.text);
        let axis = color(self.axis);
        config.chart_title.text.color = text;
        let overlays = config
            .overlays
            .iter_mut()
            .flat_map(|overlay| [&mut overlay.x_axis, &mut overlay.y_axis]);
        let colorbar = config.colorbar.as_mut().map(|bar| &mut bar.axis);
        for axis_options in [
            &mut config.top_x,
            &mut config.bottom_x,
            &mut config.left_y,
            &mut config.right_y,
        ]
        .into_iter()
        .chain(overlays)
        .chain(colorbar)
        {
            axis_options.line_color = axis;
            axis_options.label_style.color = text;
            axis_options.title_option.text.color = text;
        }
        let grid = color(self.grid);
        let minor = color(self.minor_grid);
        config.grid.major_x_color = grid;
        config.grid.major_y_color = grid;
        config.grid.minor_x_color = minor;
        config.grid.minor_y_color = minor;
        let legends = std::iter::once(&mut config.legend)
            .chain(config.overlays.iter_mut().filter_map(|o| o.legend.as_mut()));
        for legend in legends {
            legend.bg_color = color(self.legend_fill);
            legend.border_color = axis;
            // A hidden row's text is the old ink faded: it takes the new
            // ink at its fade.
            let old = legend.content.color;
            for segment in &mut legend.content.segments {
                if let Some(ink) = &mut segment.color
                    && (ink.r, ink.g, ink.b) == (old.r, old.g, old.b)
                {
                    *ink = renderer::Color { a: ink.a, ..text };
                }
            }
            legend.content.color = text;
        }
    }
}

impl FiggyStyle {
    /// The style of `visuals`: the panel fill as the background, egui's
    /// text colour for every text, its widget strokes for the axes and
    /// grid, and egui's default body text size.
    pub fn from_visuals(visuals: &egui::Visuals) -> Self {
        Self::Visuals(VisualsStyle::of(visuals))
    }

    /// [`Self::from_visuals`] with the body text size of `style`.
    pub fn from_style(style: &egui::Style) -> Self {
        let size = style
            .text_styles
            .get(&egui::TextStyle::Body)
            .map_or(DEFAULT_FONT_SIZE, |font| font.size);
        match Self::from_visuals(&style.visuals) {
            Self::Visuals(visuals) => Self::Visuals(visuals.with_font_size(size)),
            named => named,
        }
    }

    /// A figgy theme family by its value.
    pub fn named(family: ThemeFamily) -> Self {
        Self::Named(family)
    }

    /// Writes the style into `config` and `series` for a document drawn at
    /// `pixels_per_point` physical pixels per egui point.
    pub(crate) fn apply(
        &self,
        config: &mut Config,
        series: &mut [SeriesConfig],
        pixels_per_point: f32,
    ) -> Result<(), Error> {
        let kind = ChartKind::of(config, series, LayerRef::Base).unwrap_or(ChartKind::Line);
        let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point
        } else {
            1.0
        };
        match self {
            Self::Visuals(visuals) => {
                let mut theme = Theme::dashboard_on(color(visuals.background), kind);
                write_visuals(&mut theme.chrome, visuals);
                scale_chrome(&mut theme.chrome, scale);
                // Box strokes (outline, median, whiskers) are ink on the
                // plot's background, as the axes are.
                let ink = color(visuals.text);
                for item in series.iter_mut() {
                    if let renderer::data_config::DataRenderType::BoxPlot(boxes) =
                        &mut item.render_type
                    {
                        boxes.style.outline_color = ink;
                        boxes.style.median_color = ink;
                        boxes.style.whisker_color = ink;
                    }
                }
                theme.apply_chrome(config, series, ThemeScope::All)
            }
            Self::Named(family) => {
                let mut theme = family.theme(kind);
                scale_chrome(&mut theme.chrome, scale);
                let lines = &mut theme.series.lines;
                lines.line_width *= scale;
                lines.marker_size *= scale;
                theme.apply(config, series, ThemeScope::All)
            }
        }
        .map_err(|error| Error::Style(crate::error::RendererError::new(error)))
    }
}

/// egui's sRGB colour as a figgy colour.
fn color(color: egui::Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::from_rgba8(r, g, b, a)
}

fn write_visuals(chrome: &mut ChromeTheme, visuals: &VisualsStyle) {
    let text = color(visuals.text);
    let axis = color(visuals.axis);
    chrome.background = Some(color(visuals.background));
    chrome.plot_background = Some(color(visuals.plot_background));
    chrome.ink = text;
    chrome.label_ink = text;
    chrome.legend_ink = Some(text);
    chrome.frame_ink = axis;
    chrome.legend_fill = color(visuals.legend_fill);
    chrome.legend_border = axis;
    let grid = color(visuals.grid);
    let minor = color(visuals.minor_grid);
    chrome.grid.major_x.color = grid;
    chrome.grid.major_y.color = grid;
    chrome.grid.minor_x.color = minor;
    chrome.grid.minor_y.color = minor;
    let size = visuals.font_size;
    chrome.tick_label_size = size;
    chrome.legend_size = size;
    chrome.axis_title_size = size * 1.1;
    chrome.title_size = size * 1.3;
}

/// Writes the default document's ink (the renderer's own, independent of
/// egui's theme) over the chrome [`VisualsStyle::write_ink`] writes: what
/// an unstyled plot exports with, so its PNG is the same in dark and light
/// mode (#619 review, 4).
pub(crate) fn default_ink(config: &mut Config) {
    let default = renderer::default::default_config();
    config.chart_title.text.color = default.chart_title.text.color;
    let pairs = [
        (&mut config.top_x, &default.top_x),
        (&mut config.bottom_x, &default.bottom_x),
        (&mut config.left_y, &default.left_y),
        (&mut config.right_y, &default.right_y),
    ];
    for (axis, from) in pairs {
        axis.line_color = from.line_color;
        axis.label_style.color = from.label_style.color;
        axis.title_option.text.color = from.title_option.text.color;
    }
    let from = &default.bottom_x;
    let overlays = config
        .overlays
        .iter_mut()
        .flat_map(|overlay| [&mut overlay.x_axis, &mut overlay.y_axis]);
    for axis in overlays.chain(config.colorbar.as_mut().map(|bar| &mut bar.axis)) {
        axis.line_color = from.line_color;
        axis.label_style.color = from.label_style.color;
        axis.title_option.text.color = from.title_option.text.color;
    }
    config.grid.major_x_color = default.grid.major_x_color;
    config.grid.major_y_color = default.grid.major_y_color;
    config.grid.minor_x_color = default.grid.minor_x_color;
    config.grid.minor_y_color = default.grid.minor_y_color;
    let legends = std::iter::once(&mut config.legend)
        .chain(config.overlays.iter_mut().filter_map(|o| o.legend.as_mut()));
    for legend in legends {
        legend.bg_color = default.legend.bg_color;
        legend.border_color = default.legend.border_color;
        legend.content.color = default.legend.content.color;
    }
}

/// Sizes in points to the document's physical pixels.
fn scale_chrome(chrome: &mut ChromeTheme, scale: f32) {
    chrome.title_size *= scale;
    chrome.axis_title_size *= scale;
    chrome.tick_label_size *= scale;
    chrome.legend_size *= scale;
    chrome.axis_width *= scale;
    chrome.major_tick_length *= scale;
    chrome.minor_tick_length *= scale;
    // Every length the chrome draws in logical pixels, and the highlight's
    // pixel widths: the document is drawn in physical pixels (B9).
    chrome.legend_padding *= scale;
    let bar = &mut chrome.colorbar;
    bar.border_width *= scale;
    bar.thickness *= scale;
    bar.gap *= scale;
    bar.label_size *= scale;
    bar.title_size *= scale;
    let highlight = &mut chrome.highlight;
    highlight.outline_width_px *= scale;
    highlight.point_radius_extra_px *= scale;
    highlight.contour_width_extra_px *= scale;
    for line in [
        &mut chrome.grid.major_x,
        &mut chrome.grid.major_y,
        &mut chrome.grid.minor_x,
        &mut chrome.grid.minor_y,
    ] {
        line.width *= scale;
    }
}

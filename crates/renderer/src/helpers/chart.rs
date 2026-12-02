//! Chart conveniences: a sized chart, a theme, a legend from the series,
//! and margins fitted to the text (#265).

use crate::theme::{ChartKind, SubplotIndexError, Theme, ThemeError, ThemeFamily, ThemeScope};
use crate::{Chart, SeriesConfig};

impl Chart {
    /// A chart of the documented default look whose chart area is `width` ×
    /// `height` logical pixels at the origin. Its layout is kept fitted
    /// ([`crate::LayoutState::Fitted`], #357): the chart is created with
    /// its margins fitted, and every chart method that edits it (titles,
    /// ranges, legend, themes, ...) fits them again to what it then holds.
    /// A drag fixes the layout; [`Self::fit_layout`] fits it on request.
    pub fn sized(width: u32, height: u32) -> Self {
        let mut config = crate::config::Config::default();
        config.chart_area = crate::layout::ChartArea(crate::layout::Rect {
            x: 0,
            y: 0,
            width,
            height,
        });
        config.layout_state = crate::LayoutState::Fitted;
        Self::new(config)
    }

    /// A chart of the documented default look whose chart area is `width` ×
    /// `height` logical pixels with its top-left corner at `(x, y)`: a cell
    /// of a subplot grid, or a chart placed in a larger surface.
    pub fn placed(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self::sized(width, height).with_area(x, y, width, height)
    }

    /// The chart with its chart area moved to `(x, y)` and resized to
    /// `width` × `height` logical pixels, for a chart built from a
    /// document (`Config::from_categorical` and its siblings).
    pub fn with_area(mut self, x: u32, y: u32, width: u32, height: u32) -> Self {
        self.set_area(x, y, width, height);
        self
    }

    /// Move the chart area of a chart that already exists to `(x, y)` and
    /// resize it to `width` × `height` logical pixels, as a window resize
    /// does. Its insets keep their place in the plot they are nested in
    /// ([`crate::Config::follow_parent_areas`], #392).
    pub fn set_area(&mut self, x: u32, y: u32, width: u32, height: u32) {
        let before = self.config().has_insets().then(|| self.config().clone());
        let config = self.config_mut();
        config.chart_area = crate::layout::ChartArea(crate::layout::Rect {
            x,
            y,
            width,
            height,
        });
        if let Some(before) = before {
            config.follow_parent_areas(&before, None);
        }
        self.refit_kept_layout();
    }

    /// The chart with an overlay layer: a secondary y axis on the right
    /// that scales the series `series` names.
    pub fn with_overlay(mut self, y_axis: crate::config::AxisOptions, series: &[&str]) -> Self {
        self.config_mut().overlays.push(
            crate::OverlayLayer::new()
                .with_y_axis(y_axis)
                .with_link_x(true)
                .with_x_axis(crate::default::default_axis_options_x())
                .with_link_y(false)
                .with_series(series.iter().map(|id| (*id).to_owned()).collect())
                .with_legend(None),
        );
        self.refit_kept_layout();
        self
    }

    /// The chart with an overlay layer that has an X axis of its own as
    /// well: `x_axis` drawn on the top side and `y_axis` on the right, both
    /// scaling the series `series` names (`OverlayLayer::link_x` off).
    pub fn with_overlay_xy(
        mut self,
        x_axis: crate::config::AxisOptions,
        y_axis: crate::config::AxisOptions,
        series: &[&str],
    ) -> Self {
        self.config_mut().overlays.push(
            crate::OverlayLayer::new()
                .with_y_axis(y_axis)
                .with_link_x(false)
                .with_x_axis(x_axis)
                .with_link_y(false)
                .with_series(series.iter().map(|id| (*id).to_owned()).collect())
                .with_legend(None),
        );
        self.refit_kept_layout();
        self
    }

    /// A legend entry for a meaning that is not a series (a direction, a
    /// state, a condition): a filled square in `color` and `label`, a label
    /// with `$…$` spans as TeX ([`crate::text::rich_segments_from_label`]).
    /// The legend is shown.
    pub fn with_legend_swatch(mut self, label: &str, color: crate::Color) -> Self {
        let legend = &mut self.config_mut().legend;
        let mark = crate::text::RichSegment::fielded(
            crate::legend::scatter_shape_char(&crate::data_config::ScatterShape::SquareFilled),
            crate::legend::SYMBOL_FIELD_EM,
            Some(color),
        );
        crate::config::append_legend_entry_rich(
            &mut legend.content,
            vec![mark],
            crate::text::rich_segments_from_label(label),
        );
        legend.visible = true;
        self.refit_kept_layout();
        self
    }

    /// The chart with `annotation` appended to its annotation layer.
    pub fn with_annotation(mut self, annotation: crate::Annotation) -> Self {
        self.config_mut().annotations.items.push(annotation);
        self.refit_kept_layout();
        self
    }

    /// The chart with the tick labels of `bottom_x` and `left_y` written in
    /// `format`; call it after `set_x_range` / `set_y_range`, which choose one.
    pub fn with_label_format(mut self, format: crate::format::LabelFormat) -> Self {
        let config = self.config_mut();
        config.bottom_x.label_style.format = format.clone();
        config.left_y.label_style.format = format;
        self.refit_kept_layout();
        self
    }

    /// The chart with `bottom_x` printing its values as `scale * value +
    /// offset` (#273): raw counts as volts (`with_x_unit(5.0 / 32768.0,
    /// 0.0)`), kelvin as degrees Celsius (`with_x_unit(1.0, -273.15)`). The
    /// data and the axis' `min` and `max` stay in data units; the major
    /// spacing is chosen again for the shown range, as `set_x_range`
    /// chooses it ([`crate::config::AxisOptions::unit`]), and a later
    /// `set_x_range` keeps the unit and chooses it for the shown range too.
    ///
    /// Like [`Self::with_label_format`] it writes `bottom_x` alone: `top_x`
    /// keeps its own unit, so a top axis can print the same values in a
    /// second unit (set `top_x.unit` for it). A unit the axis refuses
    /// ([`crate::config::AxisOptions::validate_unit`]) is stored as given
    /// and the chart is refused by `Config::validate_chart`; nothing
    /// panics.
    pub fn with_x_unit(mut self, scale: f64, offset: f64) -> Self {
        let axis = &mut self.config_mut().bottom_x;
        *axis = axis.clone().unit(scale, offset);
        self.refit_kept_layout();
        self
    }

    /// The chart with `left_y` printing its values as `scale * value +
    /// offset` (#273), the y counterpart of [`Self::with_x_unit`]: the major
    /// spacing is chosen again for the shown range, as `set_y_range` chooses
    /// it. It writes `left_y` alone, as [`Self::with_label_format`] does:
    /// `right_y` and an overlay's y axis keep their own units. A refused
    /// unit is stored as given for `Config::validate_chart` to name.
    pub fn with_y_unit(mut self, scale: f64, offset: f64) -> Self {
        let axis = &mut self.config_mut().left_y;
        *axis = axis.clone().unit(scale, offset);
        self.refit_kept_layout();
        self
    }

    /// The chart with the tick labels of every axis (`bottom_x`, `top_x`,
    /// `left_y` and `right_y`, which is a 3D chart's z axis) making way in
    /// `mode` where they collide with the labels of the axis across them or
    /// with a break mark ([`crate::config::LabelClearanceMode`]): `Auto`
    /// (the default) drops a label whose box comes within a small visual
    /// gap of the other box (2 px in total at the default 18 px label
    /// font, `(a + b) / 18` px between an `a` px and a `b` px label),
    /// `Keep` never drops one.
    /// Set one axis' `label_style.clearance` for that axis alone.
    pub fn with_label_clearance(mut self, mode: crate::config::LabelClearanceMode) -> Self {
        let config = self.config_mut();
        for axis in [
            &mut config.bottom_x,
            &mut config.top_x,
            &mut config.left_y,
            &mut config.right_y,
        ] {
            axis.label_style.clearance = mode;
        }
        self.refit_kept_layout();
        self
    }

    /// The chart with all four grid lines (major and minor, x and y) off.
    pub fn without_grid(mut self) -> Self {
        let grid = &mut self.config_mut().grid;
        grid.show_major_x = false;
        grid.show_major_y = false;
        grid.show_minor_x = false;
        grid.show_minor_y = false;
        self.refit_kept_layout();
        self
    }

    /// The chart with its colour bar's axis title shown as `text` in the
    /// title's current style, a label with `$…$` spans as TeX
    /// ([`crate::text::rich_segments_from_label`]). A chart without a
    /// colour bar gets the default one
    /// ([`crate::default::default_colorbar_options`]), so the title is
    /// drawn either way; set its range and colormap on `Config.colorbar`.
    pub fn with_colorbar_title(mut self, text: &str) -> Self {
        let bar = self
            .config_mut()
            .colorbar
            .get_or_insert_with(crate::default::default_colorbar_options);
        let title = &mut bar.axis.title_option;
        title.text.segments = crate::text::rich_segments_from_label(text);
        title.visible = true;
        self.refit_kept_layout();
        self
    }

    /// The chart in the polar coordinates `polar` (`Config::set_polar`).
    pub fn with_polar(mut self, polar: crate::PolarOptions) -> Self {
        self.config_mut().set_polar(Some(polar));
        self.refit_kept_layout();
        self
    }

    /// The chart with `subplot` appended to its subplots.
    pub fn with_subplot(mut self, subplot: crate::Subplot) -> Self {
        self.config_mut().subplots.push(subplot);
        self.refit_kept_layout();
        self
    }

    /// One legend entry per labelled series, in order: its symbol from the
    /// series itself ([`crate::legend::series_symbol_segments`], so a colour
    /// is written once) and its label, carried as the series holds it (math
    /// spans of [`SeriesConfig::label`] included). Unlabelled series get no
    /// entry. The legend is shown.
    pub fn with_legend_from(mut self, series: &[SeriesConfig]) -> Self {
        let config = self.config_mut();
        for item in series {
            let Some(label) = &item.label else {
                continue;
            };
            let colormap = config.colorbar.as_ref().map(|bar| &bar.colormap);
            let symbol = crate::legend::series_symbol_segments(item, colormap);
            crate::legend::append_legend_entry_rich(
                &mut config.legend.content,
                symbol,
                label.segments.clone(),
            );
        }
        config.legend.visible = true;
        self.refit_kept_layout();
        self
    }

    /// Apply the theme family `name` (`gallery`, `cool-slate`, `midnight`,
    /// `warm-paper`, `dashboard` or `dashboard-dark`, [`Self::theme_names`]) to the
    /// whole document: the
    /// chart, its overlays, every subplot and every series
    /// ([`Self::apply_theme_to`] with [`ThemeScope::All`]). The base chart
    /// and every subplot take the family's member for their own kind, so a
    /// dashboard whose subplots mix kinds takes one name. A fitted layout
    /// is then fitted to the new text sizes; a `Fixed` one
    /// ([`crate::LayoutState::Fixed`], a layout the user dragged or a
    /// document drawn as saved) is kept, as every other edit keeps it. For any
    /// other look, edit a member ([`Self::theme`]) and apply it with
    /// [`Self::apply_custom_theme`].
    ///
    /// Refused, changing nothing, for a name that is not a family's
    /// ([`ThemeError::UnknownName`], which lists the family names).
    pub fn apply_theme(
        &mut self,
        name: &str,
        series: &mut [SeriesConfig],
    ) -> Result<(), ThemeError> {
        self.apply_theme_to(name, series, ThemeScope::All)
    }

    /// [`Self::apply_theme`] to the charts `scope` names ([`ThemeScope`]:
    /// the base chart alone, subplots alone, the base chart and subplots, or
    /// all), their overlays and the series drawn there
    /// ([`Theme::apply_named`]); a series drawn on a chart out of scope
    /// keeps its look. Refused
    /// also for a scope that names a subplot the chart does not have
    /// ([`ThemeError::SubplotIndex`]).
    pub fn apply_theme_to(
        &mut self,
        name: &str,
        series: &mut [SeriesConfig],
        scope: ThemeScope,
    ) -> Result<(), ThemeError> {
        // Written into the chart only once the theme is taken: a refused
        // theme changes nothing, the layout's state included (#357).
        let mut themed = self.config().clone();
        Theme::apply_named(name, &mut themed, series, scope)?;
        *self.config_mut() = themed;
        // A `Fixed` layout (a dragged or saved one) is kept, as every other
        // edit keeps it (#469).
        self.refit_kept_layout();
        Ok(())
    }

    /// The kind of the base chart ([`ChartKind::of`]), read from its
    /// coordinates, axes and `series`: the kind a custom theme for it is
    /// made for. `None` while it draws no series.
    pub fn chart_kind(&self, series: &[SeriesConfig]) -> Option<ChartKind> {
        ChartKind::of(self.config(), series, crate::LayerRef::Base)
    }

    /// The theme names [`Self::apply_theme`] takes: the family names
    /// ([`ThemeFamily::NAMES`]).
    pub fn theme_names(&self) -> &'static [&'static str] {
        ThemeFamily::NAMES
    }

    /// The theme the family `name` gives the base chart
    /// ([`Theme::for_chart`]): the member for its kind (the line member
    /// while it draws no series), to edit and apply with
    /// [`Self::apply_custom_theme`]. Refused for a name that is not a
    /// family's ([`ThemeError::UnknownName`]).
    pub fn theme(&self, name: &str, series: &[SeriesConfig]) -> Result<Theme, ThemeError> {
        Theme::for_chart(name, self.config(), series, crate::LayerRef::Base)
    }

    /// The theme the family `name` gives subplot `index`
    /// ([`Theme::for_chart`]): the member for the subplot's kind, to edit
    /// and apply with [`Self::apply_custom_theme`]. Refused as
    /// [`Self::theme`] refuses the name, and for an index past the
    /// subplots ([`ThemeError::SubplotIndex`]).
    pub fn subplot_theme(
        &self,
        index: usize,
        name: &str,
        series: &[SeriesConfig],
    ) -> Result<Theme, ThemeError> {
        SubplotIndexError::check(index, self.config().subplots.len())?;
        Theme::for_chart(name, self.config(), series, crate::LayerRef::Subplot(index))
    }

    /// Apply `theme`, a theme the host built or edited (the theme
    /// [`Self::theme`] hands out or a family's member from
    /// [`crate::theme::ThemeFamily::theme`], with any field changed), to
    /// the charts of its kind
    /// ([`Theme::apply_to_its_kind`]): the base chart and every subplot of
    /// [`Theme::kind`], or that draws no series yet, with their overlays
    /// and the series drawn there. Charts of another kind are left as they
    /// are. A fitted layout is then fitted to the new text sizes; a `Fixed`
    /// one is kept ([`Self::apply_theme`]).
    ///
    /// Refused, changing nothing, when no chart is of the theme's kind
    /// ([`ThemeError::WrongKind`]), or when the theme's draw style cannot
    /// draw a series on a chart it themes
    /// ([`ThemeError::UnsupportedDrawStyle`],
    /// [`crate::draw_style_supports`]).
    pub fn apply_custom_theme(
        &mut self,
        theme: &Theme,
        series: &mut [SeriesConfig],
    ) -> Result<(), ThemeError> {
        // As in `apply_theme_to`: a refused theme changes nothing.
        let mut themed = self.config().clone();
        theme.apply_to_its_kind(&mut themed, series, crate::draw_style_supports)?;
        *self.config_mut() = themed;
        // A `Fixed` layout (a dragged or saved one) is kept, as every other
        // edit keeps it (#469).
        self.refit_kept_layout();
        Ok(())
    }

    /// [`Self::apply_custom_theme`] to the charts `scope` names and their
    /// overlays ([`Theme::apply`], [`ThemeScope`]): `ThemeScope::Subplots(&[0])`
    /// themes an inset alone, whatever the base chart's kind. Refused, changing
    /// nothing, when a chart in scope is of another kind than the theme
    /// ([`ThemeError::WrongKind`]), when the scope names a subplot the
    /// chart does not have ([`ThemeError::SubplotIndex`]), or when the
    /// theme's draw style cannot draw a series in scope
    /// ([`ThemeError::UnsupportedDrawStyle`]).
    pub fn apply_custom_theme_to(
        &mut self,
        theme: &Theme,
        series: &mut [SeriesConfig],
        scope: ThemeScope,
    ) -> Result<(), ThemeError> {
        check_theme_draw_style(theme, self.config(), series, scope)?;
        // As in `apply_theme_to`: a refused theme changes nothing.
        let mut themed = self.config().clone();
        theme.apply(&mut themed, series, scope)?;
        *self.config_mut() = themed;
        // A `Fixed` layout (a dragged or saved one) is kept, as every other
        // edit keeps it (#469).
        self.refit_kept_layout();
        Ok(())
    }

    /// How subplot `index`'s text follows its cell (#292): `Auto` draws it
    /// at the stored sizes times [`Self::subplot_text_factor`], `Fixed` at
    /// the stored sizes. `None` for an index past the subplots.
    pub fn subplot_text_scale(&self, index: usize) -> Option<crate::SubplotTextScale> {
        self.config()
            .subplots
            .get(index)
            .map(|subplot| subplot.text_scale)
    }

    /// Set how subplot `index`'s text follows its cell
    /// ([`Self::subplot_text_scale`]); the stored text sizes stay. Refused,
    /// changing nothing, for an index past the subplots
    /// ([`SubplotIndexError`]).
    pub fn set_subplot_text_scale(
        &mut self,
        index: usize,
        mode: crate::SubplotTextScale,
    ) -> Result<(), SubplotIndexError> {
        SubplotIndexError::check(index, self.config().subplots.len())?;
        if let Some(subplot) = self.config_mut().subplots.get_mut(index) {
            subplot.text_scale = mode;
        }
        self.refit_kept_layout();
        Ok(())
    }

    /// The factor subplot `index` draws its text with now
    /// ([`crate::Config::subplot_text_factor`]): 1 for a `Fixed` subplot or
    /// a cell as large as the chart, down to 0.5 for a small cell. `None`
    /// for an index past the subplots.
    pub fn subplot_text_factor(&self, index: usize) -> Option<f32> {
        (index < self.config().subplots.len()).then(|| self.config().subplot_text_factor(index))
    }

    /// Fit the axis bands and margins to their labels and titles
    /// ([`crate::layout::auto_layout`]), measured with the font the chart's
    /// draw style renders.
    ///
    /// The layout keeps its [`crate::LayoutState`]: a `Fixed` layout fitted
    /// here is still drawn as stored afterwards and not fitted again by
    /// later edits.
    pub fn fit_layout(&mut self) {
        let measure = crate::CpuTextMeasure::for_style(&self.config().draw_style);
        let fitted = crate::layout::auto_layout(self.config(), &measure);
        *self.config_mut() = fitted;
    }
}

/// Whether `theme`'s draw style draws every series in scope
/// ([`crate::draw_style_supports`], the renderer's one answer to what each
/// style draws). A Precise theme draws everything.
pub fn check_theme_draw_style(
    theme: &Theme,
    config: &crate::Config,
    series: &[SeriesConfig],
    scope: ThemeScope,
) -> Result<(), ThemeError> {
    let in_scope =
        |item: &&SeriesConfig| scope.includes_layer(config.layer_of_series(&item.series_id));
    match series
        .iter()
        .filter(in_scope)
        .find(|item| !crate::draw_style_supports(&theme.chrome.draw_style, &item.render_type))
    {
        Some(item) => Err(ThemeError::UnsupportedDrawStyle {
            series_id: item.series_id.clone(),
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use crate::format::{AutoNumberFormat, LabelFormat};
    use crate::text_render::CpuTextMeasure;

    // #357: a new chart is fitted at creation, and refitted by its setters,
    // to the `Auto` label text it draws: the kept layout is the fit of the
    // config as it stands, and the fit leaves the format as it is.
    #[test]
    fn the_kept_layout_is_fitted_to_the_automatic_labels() {
        let auto = LabelFormat::Auto(AutoNumberFormat::DEFAULT);
        let fitted_to_itself = |chart: &crate::Chart| {
            let measure = CpuTextMeasure::for_style(&chart.config().draw_style);
            crate::layout::auto_layout(chart.config(), &measure) == *chart.config()
        };
        let mut chart = crate::Chart::sized(800, 600);
        assert_eq!(chart.config().left_y.label_style.format, auto);
        assert!(fitted_to_itself(&chart), "at creation");
        let narrow = chart.config().left_y.out_margin;
        // Wider labels: `-1000.0` … `1000.0` in steps of 0.5.
        chart.set_y_range(-1000.0, 1000.0);
        chart.config_mut().left_y.major_spacing = 0.5;
        chart.fit_layout();
        assert_eq!(chart.config().left_y.label_style.format, auto);
        assert!(fitted_to_itself(&chart), "after a refit");
        assert!(chart.config().left_y.out_margin > narrow);
        // A setter refits too; `1e9` labels stay `Auto` (powers of ten).
        chart.set_y_range(0.0, 3e9);
        assert_eq!(chart.config().left_y.label_style.format, auto);
        assert!(fitted_to_itself(&chart), "after set_y_range");
    }
}

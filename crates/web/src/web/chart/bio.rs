//! The `bio` builders on a page chart (#946): one call per builder turns
//! the host's registered columns into this chart's document.

use super::*;

impl ChartCtx<'_> {
    /// Builds `B` from `options` over the page's columns at this chart's
    /// size and installs the result as the chart's config and series in
    /// one step. The builder reads only the columns' statistics; nothing
    /// is uploaded or copied. A failure (options that do not parse, a
    /// column that is not registered or is streamed) leaves the chart as
    /// it was.
    pub(crate) fn set_bio_chart<B: serde::de::DeserializeOwned>(
        &mut self,
        options: &JsValue,
        build: impl FnOnce(
            &B,
            &renderer::Renderer,
            u32,
            u32,
        ) -> renderer::Result<renderer::bio::BioChart>,
    ) -> Result<(), JsValue> {
        if self.c.monotonic.is_some() {
            return Err(web_error(
                "wrong_kind",
                "this chart shows a monotonic document; clear it before building a bio chart",
            ));
        }
        let builder: B = from_js_strict(options, "options")?;
        let area = self.chart_config()?.chart_area.0;
        let (chart, series) =
            build(&builder, &self.renderer, area.width, area.height).map_err(js_err)?;
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(js_err)?;
        self.replace_chart_state(chart.config().clone(), series)?;
        // The builder wrote the legend and the annotations.
        self.c.legend_auto_managed = false;
        self.set_selected_annotation(None);
        Ok(())
    }
}

//! Axes, titles, legend, colorbar, annotations, decoration bounds and
//! auto-fit.

use super::*;
use renderer::theme::ThemeScope;

// ------------------------------------------------------------------
// Preset mirrors — fieldless enums cross the boundary as strings (#499).
// ------------------------------------------------------------------

/// Axis frame presets (mirror of `model::AxisPreset`), passed as a string:
/// `"BoxedInward"`, `"BoxedOutward"`, `"OpenOutward"`, `"OpenInward"`,
/// `"Minimal"`, `"Hidden"` or `"Grotrian"`. Any other string throws `code`
/// `"invalid_argument"`.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisPreset {
    BoxedInward = "BoxedInward",
    BoxedOutward = "BoxedOutward",
    OpenOutward = "OpenOutward",
    OpenInward = "OpenInward",
    Minimal = "Minimal",
    Hidden = "Hidden",
    Grotrian = "Grotrian",
}

impl AxisPreset {
    /// The model's preset; a string that names none throws.
    pub(crate) fn resolve(self) -> Result<renderer::AxisPreset, JsValue> {
        Ok(match self {
            AxisPreset::BoxedInward => renderer::AxisPreset::BoxedInward,
            AxisPreset::BoxedOutward => renderer::AxisPreset::BoxedOutward,
            AxisPreset::OpenOutward => renderer::AxisPreset::OpenOutward,
            AxisPreset::OpenInward => renderer::AxisPreset::OpenInward,
            AxisPreset::Minimal => renderer::AxisPreset::Minimal,
            AxisPreset::Hidden => renderer::AxisPreset::Hidden,
            AxisPreset::Grotrian => renderer::AxisPreset::Grotrian,
            _ => return Err(web_error("invalid_argument", "unknown axis preset")),
        })
    }
}

/// The index of the one annotation whose `id` is `id` (#315): `None` when
/// none has it, an error for an empty id or one several items share.
pub(crate) fn annotation_index_of(
    items: &[renderer::Annotation],
    id: &str,
) -> Result<Option<u32>, JsValue> {
    if id.is_empty() {
        return Err(web_error(
            "invalid_argument",
            "an annotation id must not be empty",
        ));
    }
    let mut found = None;
    for (index, item) in items.iter().enumerate() {
        if item.id == id {
            if found.is_some() {
                return Err(web_error(
                    "duplicate_id",
                    format!("more than one annotation has the id {id:?}"),
                ));
            }
            found = Some(index as u32);
        }
    }
    Ok(found)
}

/// The index of the annotation `id` names (#499): the one item with that
/// id. An unknown id throws `code` `"not_found"`, an empty one
/// `"invalid_argument"` and one several items share `"duplicate_id"`.
pub(crate) fn annotation_at(items: &[renderer::Annotation], id: &str) -> Result<usize, JsValue> {
    annotation_index_of(items, id)?
        .map(|index| index as usize)
        .ok_or_else(|| web_error("not_found", format!("no annotation has the id {id:?}")))
}

/// Give `item`, about to join `items` (in place of `items[replacing]` when
/// set), the id the id methods address it by (#499): an item without one
/// takes the first free `"annotation-<n>"` (a replacement keeps the id of
/// the item it replaces), and an id another item already has is refused
/// with `code` `"duplicate_id"`. Returns the id.
pub(crate) fn claim_annotation_id(
    items: &[renderer::Annotation],
    item: &mut renderer::Annotation,
    replacing: Option<usize>,
) -> Result<String, JsValue> {
    let others = || {
        items
            .iter()
            .enumerate()
            .filter(move |(index, _)| Some(*index) != replacing)
            .map(|(_, other)| other.id.as_str())
    };
    if item.id.is_empty() {
        item.id = match replacing.and_then(|index| items.get(index)) {
            Some(old) if !old.id.is_empty() => old.id.clone(),
            _ => (1..)
                .map(|n: u64| format!("annotation-{n}"))
                .find(|candidate| others().all(|id| id != candidate))
                .unwrap_or_default(),
        };
    } else if others().any(|id| id == item.id) {
        return Err(web_error(
            "duplicate_id",
            format!("another annotation already has the id {:?}", item.id),
        ));
    }
    Ok(item.id.clone())
}

/// Give every item of a document that arrives without an id the first free
/// `"annotation-<n>"`, as [`claim_annotation_id`] does for an added item, so
/// each item the id methods address has one (#499). A document saved before
/// annotation ids, or a config built without them, stays editable; an item
/// that has an id keeps it.
pub(crate) fn fill_annotation_ids(items: &mut [renderer::Annotation]) {
    let mut next: u64 = 1;
    for index in 0..items.len() {
        if !items[index].id.is_empty() {
            continue;
        }
        let id = loop {
            let candidate = format!("annotation-{next}");
            next = next.saturating_add(1);
            if items.iter().all(|other| other.id != candidate) {
                break candidate;
            }
        };
        items[index].id = id;
    }
}

/// The variant name of an annotation kind, as its JSON key.
pub(crate) fn annotation_kind_name(kind: &renderer::AnnotationKind) -> &'static str {
    match kind {
        renderer::AnnotationKind::ReferenceLine { .. } => "ReferenceLine",
        renderer::AnnotationKind::Span { .. } => "Span",
        renderer::AnnotationKind::Text { .. } => "Text",
        renderer::AnnotationKind::Arrow { .. } => "Arrow",
        renderer::AnnotationKind::Rect { .. } => "Rect",
        renderer::AnnotationKind::Ellipse { .. } => "Ellipse",
        renderer::AnnotationKind::Polygon { .. } => "Polygon",
        renderer::AnnotationKind::Image { .. } => "Image",
        renderer::AnnotationKind::Table(_) => "Table",
        _ => "Annotation",
    }
}

/// The `annotationPreview` JSON of `item` (#312), shared by `FiggyChart`
/// and the radial chart (#334): `{ kind, visible, drawn, canvas, document }`
/// from the placed `(canvas, document)` shapes, or `drawn: false` and the
/// skip `reason`.
pub(crate) fn annotation_preview_value(
    item: &renderer::Annotation,
    placed: Result<(serde_json::Value, serde_json::Value), renderer::AnnotationSkip>,
) -> serde_json::Value {
    let mut value = serde_json::json!({
        "kind": annotation_kind_name(&item.kind),
        "visible": item.visible,
    });
    match placed {
        Ok((canvas, document)) => {
            value["drawn"] = true.into();
            value["canvas"] = canvas;
            value["document"] = document;
        }
        Err(reason) => {
            value["drawn"] = false.into();
            value["reason"] = format!("{reason:?}").into();
        }
    }
    value
}

/// The vertex index a polygon handle name (`"v3"`) names.
pub(crate) fn vertex_handle_index(name: &str) -> Option<usize> {
    name.strip_prefix('v')?.parse().ok()
}

/// `RenderWarning::AnnotationSkipped` entries as `[{id, index, reason}]`.
pub(crate) fn annotation_warnings_json(
    warnings: &[renderer::RenderWarning],
    items: &[renderer::Annotation],
) -> Result<JsValue, JsValue> {
    let values = warnings
        .iter()
        .filter_map(|w| match w {
            renderer::RenderWarning::AnnotationSkipped { index, reason } => {
                let id = items.get(*index).map(|item| item.id.as_str());
                Some(serde_json::json!({ "id": id, "index": index, "reason": format!("{reason:?}") }))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    to_js(&values)
}

/// The scope forms the theme calls take, as a `subplot_scope` error's
/// `accepted` field lists them.
const THEME_SCOPE_FORMS: [&str; 4] = ["all", "base", "[indices]", "[\"base\", indices]"];

/// A theme scope as the theme calls take it (#499): the string `"all"` or
/// `"base"`, or an array of subplot indices that may hold `"base"`, read
/// as the text [`parse_theme_scope`] takes. Any other string is a
/// `subplot_scope` error.
fn theme_scope_text(scope: &JsValue) -> Result<String, JsValue> {
    match scope.as_string() {
        Some(name) if name == "all" || name == "base" => Ok(name),
        Some(other) => parse_theme_scope(&format!("{other:?}")).map(|_| other),
        None if scope.is_undefined() => Ok("all".to_owned()),
        None => json_text(scope, "scope"),
    }
}

/// The subplot indices a theme scope names and whether it names the base
/// chart: `"all"` and `"base"` name no index, an array of indices names
/// those subplots alone (`[0, 2]`), and an array that holds `"base"` names
/// the base chart and those subplots (`["base", 0]`). Anything else is a
/// `subplot_scope` error whose `accepted` field lists the forms.
fn parse_theme_scope(scope: &str) -> Result<(bool, Vec<usize>), JsValue> {
    let refuse = |why: String| {
        coded_error(
            &format!(
                "subplots {scope} is not \"all\", \"base\", an array of subplot indices \
                 (those subplots alone) or an array holding \"base\" and indices (the base \
                 chart and those subplots): {why}"
            ),
            "subplot_scope",
            [("accepted", js_names(&THEME_SCOPE_FORMS).into())],
        )
    };
    let list = match scope.trim() {
        "all" | "base" => return Ok((true, Vec::new())),
        list => list,
    };
    let items: Vec<serde_json::Value> =
        serde_json::from_str(list).map_err(|error| refuse(error.to_string()))?;
    let mut base = false;
    let mut indices = Vec::new();
    for item in &items {
        match item {
            serde_json::Value::String(name) if name == "base" => base = true,
            item => match item.as_u64().and_then(|index| usize::try_from(index).ok()) {
                Some(index) => indices.push(index),
                None => return Err(refuse(format!("{item} is not \"base\" or an index"))),
            },
        }
    }
    Ok((base, indices))
}

impl ChartCtx<'_> {
    pub(crate) fn auto_fit_x(&mut self, column: &str, padding: f64) -> Result<(), JsValue> {
        let mut chart = Chart::new(self.chart_config()?.clone());
        chart
            .auto_fit_x(&self.renderer, column, padding)
            .map_err(js_err)?;
        self.replace_chart_config(chart.config().clone())?;
        Ok(())
    }

    pub(crate) fn auto_fit_y(&mut self, column: &str, padding: f64) -> Result<(), JsValue> {
        let mut chart = Chart::new(self.chart_config()?.clone());
        chart
            .auto_fit_y(&self.renderer, column, padding)
            .map_err(js_err)?;
        self.replace_chart_config(chart.config().clone())?;
        Ok(())
    }

    pub(crate) fn auto_fit_overlay_y(
        &mut self,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        if layer >= self.chart_config()?.overlays.len() {
            return Err(web_error(
                "not_found",
                "overlay layer index is out of range",
            ));
        }
        let mut chart = Chart::new(self.chart_config()?.clone());
        chart
            .auto_fit_overlay_y_union(&self.renderer, layer, &[column], padding)
            .map_err(js_err)?;
        self.replace_chart_config(chart.config().clone())?;
        Ok(())
    }

    pub(crate) fn auto_fit_overlay_x(
        &mut self,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        if layer >= self.chart_config()?.overlays.len() {
            return Err(web_error(
                "not_found",
                "overlay layer index is out of range",
            ));
        }
        let mut chart = Chart::new(self.chart_config()?.clone());
        chart
            .auto_fit_overlay_x_union(&self.renderer, layer, &[column], padding)
            .map_err(js_err)?;
        self.replace_chart_config(chart.config().clone())?;
        Ok(())
    }

    pub(crate) fn auto_fit_subplot(
        &mut self,
        index: usize,
        axis: &str,
        columns: Vec<String>,
        padding: f64,
    ) -> Result<(), JsValue> {
        if index >= self.chart_config()?.subplots.len() {
            return Err(web_error("not_found", "subplot index is out of range"));
        }
        let ids: Vec<&str> = columns.iter().map(String::as_str).collect();
        let mut chart = Chart::new(self.chart_config()?.clone());
        match axis {
            "x" => chart.auto_fit_subplot_x_union(&self.renderer, index, &ids, padding),
            "y" => chart.auto_fit_subplot_y_union(&self.renderer, index, &ids, padding),
            _ => return Err(web_error("invalid_argument", "axis must be \"x\" or \"y\"")),
        }
        .map_err(js_err)?;
        self.replace_chart_config(chart.config().clone())?;
        Ok(())
    }

    pub(crate) fn fit_ranges(&mut self) -> Result<(), JsValue> {
        let mut chart = Chart::new(self.chart_config()?.clone());
        let mut series = self.chart_series()?.to_vec();
        self.renderer
            .fit_ranges(&mut chart, &mut series)
            .map_err(js_err)?;
        self.replace_chart_state(chart.config().clone(), series)?;
        // The links' exits in the fitted layout (#357): the gather is
        // submitted here and the frame that finds it complete writes them.
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.fit_link_exits())
            .map_err(js_err)?;
        // The radius labels' ray over polar bars (#417), the same way.
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.fit_radial_labels())
            .map_err(js_err)?;
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn fit_config(
        &self,
        config_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        let candidate: renderer::Config = from_js(&config_json, "config_json")?;
        let fitted = self
            .renderer
            .fit_config(&candidate, self.chart_series()?, padding)
            .map_err(js_err)?;
        to_js(&fitted)
    }

    pub(crate) fn fit_y_axes_config(
        &self,
        config_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        let candidate: renderer::Config = from_js(&config_json, "config_json")?;
        let fitted = self
            .renderer
            .fit_y_axes_config(&candidate, self.chart_series()?, padding)
            .map_err(js_err)?;
        to_js(&fitted)
    }

    pub(crate) fn fit_config_scoped(
        &self,
        config_json: JsValue,
        scope_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        let scope_json = json_text(&scope_json, "scope")?;
        let scope_json = scope_json.as_str();
        let candidate: renderer::Config = from_js(&config_json, "config_json")?;
        let scope = crate::fit_scope_from_json(scope_json)
            .map_err(|error| web_error("invalid_argument", error))?;
        let fitted = self
            .renderer
            .fit_config_scoped(&candidate, self.chart_series()?, padding, &scope.scope())
            .map_err(js_err)?;
        to_js(&fitted)
    }

    pub(crate) fn fit_point_size_domain(&mut self, series_id: &str) -> Result<(), JsValue> {
        let mut series = self.chart_series()?.to_vec();
        let item = series
            .iter_mut()
            .find(|item| item.series_id == series_id)
            .ok_or_else(|| web_error("not_found", "no series with this id in the chart"))?;
        self.renderer.fit_point_size_domain(item).map_err(js_err)?;
        let config = self.chart_config()?.clone();
        self.replace_chart_state(config, series)?;
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn fit_vector_scale(&mut self, series_id: &str, target: f64) -> Result<(), JsValue> {
        let mut series = self.chart_series()?.to_vec();
        let config = self.chart_config()?.clone();
        let item = series
            .iter_mut()
            .find(|item| item.series_id == series_id)
            .ok_or_else(|| web_error("not_found", "no series with this id in the chart"))?;
        self.renderer
            .fit_vector_scale(&config, item, target)
            .map_err(js_err)?;
        self.replace_chart_state(config, series)?;
        self.request_host_redraw();
        Ok(())
    }

    /// Begin `autoFitAll` (#722): `Ok(None)` when it is done already (a
    /// streamed chart's fit is a request the stream answers), else the
    /// ticket of the reduction, or `Err(EngineNotReady)` mapped to `None`
    /// ticket with `needs_engine` when the first fit needs the extent
    /// engine compiled first.
    pub(crate) fn begin_auto_fit_all(&mut self, padding: f64) -> Result<AutoFitBegin, JsValue> {
        // A monotonic chart is auto-scaled by its full call (#271).
        if self.c.monotonic.is_some() {
            return Err(web_error(
                "monotonic_chart",
                "a monotonic chart auto-scales with set_monotonic(..., \"autoscale\")",
            ));
        }
        if self.request_stream_auto_fit(padding)? {
            self.request_host_redraw();
            return Ok(AutoFitBegin::Done);
        }
        match self
            .renderer
            .chart(self.c.chart_id)
            .and_then(|chart| chart.begin_auto_fit_all(padding))
        {
            // The first fit that needs a reduction compiles the engine.
            Err(renderer::FiggyError::GpuExtent(renderer::GpuExtentError::EngineNotReady)) => {
                Ok(AutoFitBegin::NeedsEngine)
            }
            ticket => Ok(AutoFitBegin::Ticket(ticket.map_err(js_err)?)),
        }
    }

    /// Commit a resolved `autoFitAll`.
    pub(crate) fn commit_auto_fit_all(
        &mut self,
        resolved: renderer::ResolvedAutoFitAll,
    ) -> Result<(), JsValue> {
        self.renderer
            .commit_auto_fit_all(resolved)
            .map_err(js_err)?;
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn auto_fit_colorbar(&mut self, padding: f64) -> Result<(), JsValue> {
        let mut z_extent = FitExtent::EMPTY;
        for cfg in self.chart_series()? {
            let mut union = |id: &str| -> Result<(), JsValue> {
                z_extent.union(&Chart::slot_extent(&self.renderer, id).map_err(js_err)?);
                Ok(())
            };
            match &cfg.render_type {
                DataRenderType::Field(renderer::data_config::FieldSeries { matrix, .. }) => {
                    for id in &matrix.columns {
                        union(id)?;
                    }
                }
                // A mesh colours by its value column (#210).
                DataRenderType::TriMesh(mesh) => union(&mesh.values.column)?,
                // A polygon series coloured by value (#650).
                DataRenderType::Polygons(polygons) => {
                    if let renderer::PolygonColor::Value { column } = &polygons.color_by {
                        union(column)?;
                    }
                }
                // An edge series coloured by value (#669).
                DataRenderType::Edges(edges) => {
                    if let Some(map) = &edges.color_map {
                        union(&map.column)?;
                    }
                }
                // A fish series coloured by value (#674).
                DataRenderType::Fish(fish) => {
                    if let renderer::PolygonColor::Value { column } = &fish.color_by {
                        union(column)?;
                    }
                }
                // A molecule coloured by value (#560).
                DataRenderType::Molecule(molecule) => {
                    if let Some(value) = &molecule.value {
                        union(value)?;
                    }
                }
                // A cartoon coloured by value (#562).
                DataRenderType::Cartoon(cartoon) => {
                    if let Some(value) = &cartoon.value {
                        union(value)?;
                    }
                }
                DataRenderType::Xy(renderer::data_config::XySeries {
                    scatter: Some(scatter),
                    ..
                }) => {
                    if let Some(map) = &scatter.point_color_map {
                        union(&map.column)?;
                    }
                }
                DataRenderType::Ternary(TernarySeries {
                    scatter: Some(scatter),
                    ..
                }) => {
                    if let Some(map) = &scatter.point_color_map {
                        union(&map.column)?;
                    }
                }
                // A vector's colour map: a column or a grid's columns.
                DataRenderType::Vector(_) => match vector_columns(&cfg.render_type) {
                    Some(VectorColumns::Points { color, .. }) => {
                        if let Some(color) = color {
                            union(color)?;
                        }
                    }
                    Some(VectorColumns::Grid { color, .. }) => {
                        if let Some(grid) = color {
                            for id in &grid.columns {
                                union(id)?;
                            }
                        }
                    }
                    None => {}
                },
                DataRenderType::Streamlines(StreamlineSeries { color_map, .. }) => {
                    if let Some(map) = color_map {
                        union(&map.column)?;
                    }
                }
                // A tile matrix's colour column maps through the
                // colourbar (#648).
                DataRenderType::TileMatrix(tiles) => {
                    if let Some(map) = &tiles.color_map {
                        union(&map.column)?;
                    }
                }
                // A Feynman series maps no value (#234), nor does a
                // monotonic one (#271).
                DataRenderType::Feynman(_) | DataRenderType::MonotonicLine(_) => {}
                // Nor does a tree (#646): its colours are its style.
                DataRenderType::Tree(_) => {}
                // An energy-level series' mapped transition values are SSOT
                // (#203): each finite one widens the extent.
                DataRenderType::EnergyLevels(levels) => {
                    if levels.style.transition.color_by_value {
                        for value in levels.transitions.iter().filter_map(|t| t.value) {
                            if value.is_finite() {
                                z_extent.union(&FitExtent {
                                    min: value,
                                    max: value,
                                    min_positive: (value > 0.0).then_some(value),
                                });
                            }
                        }
                    }
                }
                // A parallel series' colour column maps through the colourbar.
                DataRenderType::Parallel(ParallelSeries { color_column, .. }) => {
                    if let Some(column) = color_column {
                        union(column)?;
                    }
                }
                // An image's colours are its data: the colourbar maps none
                // of its channels.
                DataRenderType::RgbImage(_)
                | DataRenderType::ChannelImage(_)
                | DataRenderType::Xy(renderer::data_config::XySeries { scatter: None, .. })
                | DataRenderType::Histogram(_)
                | DataRenderType::CategoryBars(_)
                | DataRenderType::BoxPlot(_)
                | DataRenderType::RangeBars(_)
                | DataRenderType::RangeLinks(_)
                | DataRenderType::Ribbon(_)
                | DataRenderType::Radar(_)
                | DataRenderType::Ternary(TernarySeries { scatter: None, .. }) => {}
                _ => {}
            }
        }
        let mut chart = Chart::new(self.chart_config()?.clone());
        chart.auto_fit_colorbar_extent(&z_extent, padding);
        self.replace_chart_config(chart.config().clone())?;
        self.request_host_redraw();
        Ok(())
    }

    // ---- titles ----

    pub(crate) fn set_title(&mut self, text: &str) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        set_chart_title_label(&mut config, text);
        self.replace_chart_config(config)
    }

    pub(crate) fn set_x_title(&mut self, text: &str) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        config.bottom_x.title_option.text.segments = rich_segments_from_label(text);
        self.replace_chart_config(config)
    }

    pub(crate) fn set_y_title(&mut self, text: &str) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        config.left_y.title_option.text.segments = rich_segments_from_label(text);
        self.replace_chart_config(config)
    }

    pub(crate) fn set_colorbar_title(&mut self, text: &str) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        let bar = config
            .colorbar
            .as_mut()
            .ok_or_else(|| web_error("no_colorbar", "colorbar title needs Config.colorbar"))?;
        bar.axis.title_option.text.segments = rich_segments_from_label(text);
        bar.axis.title_option.visible = !text.is_empty();
        self.replace_chart_config(config)
    }

    pub(crate) fn set_colorbar_axis(&mut self, json: JsValue) -> Result<(), JsValue> {
        let axis: renderer::config::AxisOptions = from_js_strict(&json, "json")?;
        let mut config = self.chart_config()?.clone();
        let bar = config
            .colorbar
            .as_mut()
            .ok_or_else(|| web_error("no_colorbar", "colorbar axis needs Config.colorbar"))?;
        bar.axis = axis;
        self.replace_chart_config(config)
    }

    // ---- presets ----

    pub(crate) fn apply_axis_preset(&mut self, preset: AxisPreset) -> Result<(), JsValue> {
        let p = preset.resolve()?;
        let mut config = self.chart_config()?.clone();
        config.apply_axis_preset(p);
        self.replace_chart_config(config)
    }

    pub(crate) fn apply_color_cycle(&mut self, cycle: ColorCycle) -> Result<(), JsValue> {
        let cycle = cycle.resolve()?;
        let mut series = self.chart_series()?.to_vec();
        let mut config = self.chart_config()?.clone();
        // The SSOT palette method (#357): series `i` takes colour `i`, and
        // the legends derived from the series follow.
        config.apply_palette(&mut series, cycle.colors());
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(js_err)?;
        let count = series.len();
        self.replace_chart_state(config, series)?;
        self.c.cycle = cycle;
        self.c.color_seq = count;
        Ok(())
    }

    pub(crate) fn apply_publication_3d(&mut self) -> Result<bool, JsValue> {
        let mut series = self.chart_series()?.to_vec();
        let mut config = self.chart_config()?.clone();
        let lit = config.apply_publication_3d(&mut series);
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(js_err)?;
        self.replace_chart_state(config, series)?;
        Ok(lit)
    }

    pub(crate) fn reset_legend_from_series_labels(&mut self) -> Result<(), JsValue> {
        let series = self.chart_series()?;
        let mut entries: Vec<(SeriesConfig, RichText)> = Vec::new();
        entries.try_reserve(series.len()).map_err(js_err)?;
        for cfg in series {
            if let Some(label) = &cfg.label {
                entries.push((cfg.clone(), label.clone()));
            }
        }

        let mut config = self.chart_config()?.clone();
        config.legend.content.segments.clear();
        for (cfg, label) in entries {
            renderer::config::append_legend_entry_rich(
                &mut config.legend.content,
                renderer::config::series_symbol_segments(
                    &cfg,
                    config.colorbar.as_ref().map(|bar| &bar.colormap),
                ),
                label.segments,
            );
        }
        config.legend.visible = !config.legend.content.segments.is_empty();
        self.replace_chart_config(config)?;
        self.c.legend_auto_managed = true;
        Ok(())
    }

    pub(crate) fn set_selected_annotation(&mut self, selected: Option<usize>) {
        if self.c.selected_annotation != selected {
            self.c.selected_annotation = selected;
            self.c.annotation_selection_dirty = true;
            self.c.redraw_pending = true;
        }
    }

    pub(crate) fn annotation_hit_id(&self, index: usize) -> Result<HitId, JsValue> {
        self.c
            .view
            .annotation_map()
            .find(index)
            .ok_or_else(|| web_error("stale", "annotation is not drawn in the current frame"))
    }

    /// Move an annotation or one of its handles by a delta in physical
    /// canvas pixels, the frame's anchor space. `Ok(false)` for a
    /// rejected move; the config is unchanged then.
    pub(crate) fn move_annotation(
        &mut self,
        index: usize,
        dx: f32,
        dy: f32,
        handle: Option<ModelResizeHandle>,
    ) -> Result<bool, JsValue> {
        let id = self.annotation_hit_id(index)?;
        let map = self.c.view.annotation_map();
        let mut config = self.chart_config()?.clone();
        let result = match handle {
            Some(h) => map.resize_by(&mut config.annotations, id, h, dx, dy),
            // A text box or arrow snaps to guides (#440).
            None => map.drag_snapped(&mut config.annotations, id, dx, dy, &mut self.c.drag_snap),
        };
        if handle.is_none() {
            self.show_annotation_guides(self.c.drag_snap.guides());
        }
        if result != Some(NudgeResult::Moved) {
            return Ok(false);
        }
        self.replace_chart_config(config)?;
        Ok(true)
    }

    // ---- annotation layer ----

    pub(crate) fn annotations(&self) -> Result<JsValue, JsValue> {
        let map = self.c.view.annotation_map();
        let items = &self.chart_config()?.annotations.items;
        let values = map
                .entries()
                .filter_map(|(id, e)| {
                    let item = items.get(e.index)?;
                    let b = map.selection_box(id)?;
                    let r = b.rect();
                    Some(serde_json::json!({
                        "index": e.index,
                        "id": item.id,
                        "element": e.id().element_id(),
                        "kind": annotation_kind_name(&item.kind),
                        "rect": [r.x, r.y, r.width, r.height],
                        "handles": b.handles().iter().map(|r| vec![r.x, r.y, r.width, r.height]).collect::<Vec<_>>(),
                        "selected": self.c.selected_annotation == Some(e.index),
                    }))
                })
                .collect::<Vec<_>>();
        to_js(&values)
    }

    pub(crate) fn hit_annotation(&self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let map = self.c.view.annotation_map();
        let Some(index) = map
            .hit_test([x, y])
            .and_then(|id| map.element(id))
            .map(|e| e.index)
        else {
            return Ok(None);
        };
        Ok(self
            .chart_config()?
            .annotations
            .items
            .get(index)
            .map(|item| item.id.clone()))
    }

    pub(crate) fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
        let index = match id {
            Some(id) => Some(annotation_at(&self.chart_config()?.annotations.items, &id)?),
            None => None,
        };
        if index.is_some() && self.chart_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(index);
        Ok(())
    }

    pub(crate) fn selected_annotation(&self) -> Result<Option<String>, JsValue> {
        let items = &self.chart_config()?.annotations.items;
        Ok(self
            .c
            .selected_annotation
            .and_then(|index| items.get(index))
            .map(|item| item.id.clone()))
    }

    pub(crate) fn annotation_ids(&self) -> Result<js_sys::Array, JsValue> {
        let array = js_sys::Array::new();
        for item in &self.chart_config()?.annotations.items {
            array.push(&JsValue::from_str(&item.id));
        }
        Ok(array)
    }

    pub(crate) fn annotation_handle(
        &self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        let index = annotation_at(&self.chart_config()?.annotations.items, id)?;
        // An annotation not drawn in the current frame has no handle.
        let map = self.c.view.annotation_map();
        Ok(map
            .find(index)
            .and_then(|hit| map.hit_resize_handle(hit, [x, y]))
            .map(|h| format!("{h:?}")))
    }

    pub(crate) fn annotation_vertex(
        &self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        let index = annotation_at(&self.chart_config()?.annotations.items, id)?;
        let map = self.c.view.annotation_map();
        Ok(map
            .find(index)
            .and_then(|hit| map.hit_vertex(hit, [x, y]))
            .map(|i| format!("v{i}")))
    }

    pub(crate) fn drag_annotation(
        &mut self,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(web_error("invalid_argument", "drag must be finite"));
        }
        let index = annotation_at(&self.chart_config()?.annotations.items, id)?;
        if let Some(vertex) = handle.as_deref().and_then(vertex_handle_index) {
            let hit = self.annotation_hit_id(index)?;
            let map = self.c.view.annotation_map();
            let mut config = self.chart_config()?.clone();
            let result = map.drag_vertex(&mut config.annotations, hit, vertex, dx, dy);
            if result != Some(NudgeResult::Moved) {
                return Ok(false);
            }
            self.replace_chart_config(config)?;
            return Ok(true);
        }
        use ModelResizeHandle::*;
        let handle = handle
            .map(|name| {
                [N, S, W, E, NW, NE, SW, SE]
                    .into_iter()
                    .find(|h| format!("{h:?}") == name)
                    .ok_or_else(|| web_error("invalid_argument", "unknown resize handle"))
            })
            .transpose()?;
        self.move_annotation(index, dx, dy, handle)
    }

    pub(crate) fn add_annotation(&mut self, item: JsValue) -> Result<String, JsValue> {
        let mut item: renderer::Annotation = from_js_strict(&item, "annotation")?;
        let mut config = self.chart_config()?.clone();
        let id = claim_annotation_id(&config.annotations.items, &mut item, None)?;
        config.annotations.items.try_reserve(1).map_err(js_err)?;
        config.annotations.items.push(item);
        self.replace_chart_config(config)?;
        Ok(id)
    }

    pub(crate) fn add_corner_note(
        &mut self,
        text: JsValue,
        corner: &str,
    ) -> Result<String, JsValue> {
        let text: renderer::text::RichText = from_js_strict(&text, "text")?;
        let corner: renderer::NoteAlign =
            serde_json::from_value(serde_json::Value::String(corner.into()))
                .map_err(|_| web_error("invalid_argument", "unknown note corner"))?;
        let mut config = self.chart_config()?.clone();
        let index = config.annotations.add_corner_note(text, corner);
        let items = &mut config.annotations.items;
        let mut note = items.remove(index);
        let id = claim_annotation_id(items, &mut note, None)?;
        items.insert(index, note);
        self.replace_chart_config(config)?;
        Ok(id)
    }

    pub(crate) fn set_annotation(&mut self, id: &str, item: JsValue) -> Result<(), JsValue> {
        let mut item: renderer::Annotation = from_js_strict(&item, "annotation")?;
        let mut config = self.chart_config()?.clone();
        let index = annotation_at(&config.annotations.items, id)?;
        claim_annotation_id(&config.annotations.items, &mut item, Some(index))?;
        config.annotations.items[index] = item;
        self.replace_chart_config(config)
    }

    pub(crate) fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        let index = annotation_at(&config.annotations.items, id)?;
        config.annotations.items.remove(index);
        self.replace_chart_config(config)?;
        let selected = match self.c.selected_annotation {
            Some(i) if i == index => None,
            Some(i) if i > index => Some(i - 1),
            other => other,
        };
        self.set_selected_annotation(selected);
        Ok(())
    }

    pub(crate) fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        let mut config = self.chart_config()?.clone();
        config.annotations.visible = visible;
        self.replace_chart_config(config)
    }

    pub(crate) fn pointer_to_anchor(&self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
        let kind = match kind {
            "Data" => renderer::AnchorKind::Data,
            "Ratio" => renderer::AnchorKind::Ratio,
            _ => {
                return Err(web_error(
                    "invalid_argument",
                    "anchor kind must be \"Data\" or \"Ratio\"",
                ));
            }
        };
        use renderer::AnnotationSpace;
        let anchor = self
            .c
            .view
            .annotation_map()
            .space()
            .px_to_anchor([x, y], kind);
        to_js(&anchor)
    }

    pub(crate) fn annotation_warnings(&self) -> Result<JsValue, JsValue> {
        annotation_warnings_json(
            self.c.view.render_warnings(),
            &self.chart_config()?.annotations.items,
        )
    }

    pub(crate) fn decoration_bounds(&self, target: &str) -> Result<JsValue, JsValue> {
        let (config, _, scale) = self.display_config()?;
        let annotations = self.c.view.annotation_map();
        if let Some(b) = annotations
            .entries()
            .find(|(_, e)| e.id().element_id() == target)
            .and_then(|(id, _)| annotations.selection_box(id))
        {
            let r = b.rect();
            let value = serde_json::json!({
                "rect": [r.x, r.y, r.width, r.height],
                "handles": b.handles().iter().map(|r| vec![r.x, r.y, r.width, r.height]).collect::<Vec<_>>(),
            });
            return to_js(&value);
        }
        let measure = CpuTextMeasure::for_style(&config.draw_style);
        // The size legend reads its series (#798), drawn at the display's
        // scale.
        if let Some(part) = renderer::size_legend::SizeLegendRef::from_element_id(target) {
            let value = renderer::size_legend::size_legend_selection_box(
                &config,
                self.chart_series()?,
                part,
                &measure,
                scale,
            )
            .map(|b| {
                let r = b.rect();
                serde_json::json!({ "rect": [r.x, r.y, r.width, r.height], "handles": [] })
            });
            return to_js(&value);
        }
        let id = self.c.hitmap.find(target);
        let value = id
                .and_then(|id| self.c.hitmap.selection_box(id, &config, &measure))
                .map(|b| {
                    let r = b.rect();
                    let mut value = serde_json::json!({
                        "rect": [r.x, r.y, r.width, r.height],
                        "handles": b.handles().iter().map(|r| vec![r.x, r.y, r.width, r.height]).collect::<Vec<_>>(),
                    });
                    // An element that outlines its parts (polar tick labels,
                    // the polar ray) gets one polygon per part: the shapes
                    // the canvas strokes and the hit test answers within.
                    if let renderer::SelectionOutline::Parts(parts) = b.outline() {
                        let outline: Vec<Vec<[f32; 2]>> = parts
                            .iter()
                            .map(|part| renderer::select::part_outline(part).corners().to_vec())
                            .collect();
                        value["outline"] = serde_json::json!(outline);
                    }
                    // A polar category label's ring of angle labels (#309):
                    // the dashed circle drawn with the selection, grabbed
                    // to move every label together.
                    if let Some((center, radius)) = b.ring() {
                        value["ring"] = serde_json::json!({ "center": center, "radius": radius });
                    }
                    value
                });
        to_js(&value)
    }
}

// ------------------------------------------------------------------
// Subplot frames (#205): where each subplot sits and its plot background.
// ------------------------------------------------------------------

impl ChartCtx<'_> {
    pub(crate) fn set_subplot_area(&mut self, index: usize, area: JsValue) -> Result<(), JsValue> {
        let Rect {
            x,
            y,
            width,
            height,
        } = from_js_strict(&area, "area").map_err(|_| {
            web_error(
                "invalid_argument",
                "the area must be { x, y, width, height } in whole document pixels",
            )
        })?;
        let mut config = self.chart_config()?.clone();
        check_subplot(index, config.subplots.len())?;
        let area = renderer::layout::ChartArea(Rect {
            x,
            y,
            width,
            height,
        });
        config.set_subplot_area(index, area).map_err(|error| {
            coded_error(
                &format!(
                    "subplot {index} cannot take a {width}x{height} frame ({error:?}): its plot \
                     would be empty; give it a larger frame"
                ),
                "subplot_area",
                [("index", JsValue::from(index as f64))],
            )
        })?;
        self.replace_chart_config(config)
    }

    pub(crate) fn subplot_area(&self, index: usize) -> Result<JsValue, JsValue> {
        let subplots = &self.chart_config()?.subplots;
        check_subplot(index, subplots.len())?;
        let subplot = subplots
            .get(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        to_js(&subplot.config.chart_area.0)
    }

    /// Dock subplot `index` to a side of another panel's plot (#647), or
    /// undock it with `null`. A dock links the axis the track shares to
    /// the panel it docks to, as `Subplot::docked` does; undocking keeps
    /// the links and the frame where it was.
    pub(crate) fn set_subplot_dock(&mut self, index: usize, dock: JsValue) -> Result<(), JsValue> {
        let dock: Option<renderer::TrackDock> = if dock.is_null() || dock.is_undefined() {
            None
        } else {
            Some(from_js_strict(&dock, "dock").map_err(|_| {
                web_error(
                    "invalid_argument",
                    "the dock must be { parent, side, gap?, thickness } or null",
                )
            })?)
        };
        let mut config = self.chart_config()?.clone();
        check_subplot(index, config.subplots.len())?;
        let subplot = config
            .subplots
            .get_mut(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        if let Some(dock) = dock {
            if dock.side.shares_x() {
                subplot.link_x = Some(dock.parent);
            } else {
                subplot.link_y = Some(dock.parent);
            }
        }
        subplot.dock = dock;
        self.replace_chart_config(config)
    }

    pub(crate) fn subplot_dock(&self, index: usize) -> Result<JsValue, JsValue> {
        let subplots = &self.chart_config()?.subplots;
        check_subplot(index, subplots.len())?;
        let subplot = subplots
            .get(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        to_js(&subplot.dock)
    }

    pub(crate) fn set_background(&mut self, color: JsValue) -> Result<(), JsValue> {
        let color = color_arg(&color, "background")?;
        let mut config = self.chart_config()?.clone();
        config.background = color;
        self.replace_chart_config(config)
    }

    pub(crate) fn apply_theme(&mut self, name: &str) -> Result<(), JsValue> {
        self.apply_theme_to(name, JsValue::from_str("all"))
    }

    pub(crate) fn apply_theme_to(&mut self, name: &str, scope: JsValue) -> Result<(), JsValue> {
        self.write_theme(&theme_scope_text(&scope)?, |config, series, scope| {
            renderer::theme::Theme::apply_named(name, config, series, scope)
        })
    }

    pub(crate) fn theme(&self, name: &str) -> Result<JsValue, JsValue> {
        let theme = renderer::theme::Theme::for_chart(
            name,
            self.chart_config()?,
            self.chart_series()?,
            renderer::LayerRef::Base,
        )
        .map_err(theme_error)?;
        theme_to_js(&theme)
    }

    pub(crate) fn theme_with_palette(
        &self,
        name: &str,
        cycle: ColorCycle,
    ) -> Result<JsValue, JsValue> {
        let theme = renderer::theme::Theme::for_chart(
            name,
            self.chart_config()?,
            self.chart_series()?,
            renderer::LayerRef::Base,
        )
        .map_err(theme_error)?
        .with_palette(cycle.resolve()?);
        theme_to_js(&theme)
    }

    pub(crate) fn subplot_theme(&self, index: usize, name: &str) -> Result<JsValue, JsValue> {
        let config = self.chart_config()?;
        check_subplot(index, config.subplots.len())?;
        let theme = renderer::theme::Theme::for_chart(
            name,
            config,
            self.chart_series()?,
            renderer::LayerRef::Subplot(index),
        )
        .map_err(theme_error)?;
        theme_to_js(&theme)
    }

    pub(crate) fn apply_custom_theme(&mut self, theme: JsValue) -> Result<(), JsValue> {
        let theme = theme_from_js(&theme)?;
        self.write_theme("all", |config, series, _| {
            theme.apply_to_its_kind(config, series, renderer::draw_style_supports)
        })
    }

    pub(crate) fn apply_custom_theme_to(
        &mut self,
        theme: JsValue,
        scope: JsValue,
    ) -> Result<(), JsValue> {
        let theme = theme_from_js(&theme)?;
        self.write_theme(&theme_scope_text(&scope)?, |config, series, scope| {
            renderer::check_theme_draw_style(&theme, config, series, scope)?;
            theme.apply(config, series, scope)
        })
    }

    /// Run `write` on a copy of the chart and its series with the scope
    /// `subplots` names, then fit the layout and adopt the copy: the one
    /// path of every theme call. A refusal throws a theme error
    /// ([`theme_error`]) and changes nothing.
    fn write_theme(
        &mut self,
        subplots: &str,
        write: impl FnOnce(
            &mut renderer::Config,
            &mut [renderer::SeriesConfig],
            ThemeScope,
        ) -> Result<(), renderer::theme::ThemeError>,
    ) -> Result<(), JsValue> {
        let (base, indices) = parse_theme_scope(subplots)?;
        let scope = match (subplots.trim(), base) {
            ("all", _) => ThemeScope::All,
            ("base", _) => ThemeScope::Base,
            (_, true) => ThemeScope::BaseAnd(&indices),
            (_, false) => ThemeScope::Subplots(&indices),
        };
        let mut config = self.chart_config()?.clone();
        let mut series = self.chart_series()?.to_vec();
        write(&mut config, &mut series, scope).map_err(theme_error)?;
        // A chart with monotonic series keeps its layout: the layout fit can
        // move the plot's edges, so it is `fit_layout`, which takes the
        // groups' sources (#271).
        let config = if self.has_monotonic()? {
            config
        } else {
            let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
            renderer::layout::auto_layout(&config, &measure)
        };
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(js_err)?;
        self.replace_chart_state(config, series)
    }

    pub(crate) fn set_subplot_background(
        &mut self,
        index: usize,
        color: JsValue,
    ) -> Result<(), JsValue> {
        check_subplot(index, self.chart_config()?.subplots.len())?;
        let color = color_arg(&color, "subplot_background")?;
        let mut config = self.chart_config()?.clone();
        let subplot = config
            .subplots
            .get_mut(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        subplot.config.plot_background = color;
        self.replace_chart_config(config)
    }

    pub(crate) fn set_subplot_text_scale(
        &mut self,
        index: usize,
        mode: &str,
    ) -> Result<(), JsValue> {
        let text_scale = match mode {
            "Auto" => renderer::SubplotTextScale::Auto,
            "Fixed" => renderer::SubplotTextScale::Fixed,
            other => {
                return Err(coded_error(
                    &format!("subplot text mode {other:?} is not \"Auto\" or \"Fixed\""),
                    "subplot_text_mode",
                    [("accepted", js_names(&["Auto", "Fixed"]).into())],
                ));
            }
        };
        let mut config = self.chart_config()?.clone();
        check_subplot(index, config.subplots.len())?;
        let subplot = config
            .subplots
            .get_mut(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        subplot.text_scale = text_scale;
        self.replace_chart_config(config)
    }

    pub(crate) fn subplot_text_scale(&self, index: usize) -> Result<String, JsValue> {
        let subplots = &self.chart_config()?.subplots;
        check_subplot(index, subplots.len())?;
        let subplot = subplots
            .get(index)
            .ok_or_else(|| web_error("not_found", format!("no subplot {index}")))?;
        Ok(match subplot.text_scale {
            renderer::SubplotTextScale::Auto => "Auto",
            renderer::SubplotTextScale::Fixed => "Fixed",
            // #551: a variant this renderer does not know; covered by
            // `SubplotTextScale::ALL`.
            _ => {
                return Err(web_error(
                    "internal",
                    "a subplot text scale this build does not know",
                ));
            }
        }
        .to_owned())
    }

    pub(crate) fn subplot_text_factor(&self, index: usize) -> Result<f32, JsValue> {
        let config = self.chart_config()?;
        check_subplot(index, config.subplots.len())?;
        Ok(config.subplot_text_factor(index))
    }

    pub(crate) fn insets(&self) -> Result<js_sys::Array, JsValue> {
        Ok(self
            .chart_config()?
            .insets()
            .map(|index| JsValue::from(index as f64))
            .collect())
    }
}

// ------------------------------------------------------------------
// Editor queries (#312): read-only answers from the renderer's own
// placement, layout and legend code. None of them changes the document,
// the selection, the undo state or the raster.
// ------------------------------------------------------------------

impl ChartCtx<'_> {
    /// The installed document as the canvas shows it now.
    fn with_shown_document<T>(
        &self,
        read: impl FnOnce(&ShownDocument<'_>) -> Result<T, JsValue>,
    ) -> Result<T, JsValue> {
        let logical = self.chart_config()?;
        let (placed, _, scale) = self.display_config()?;
        read(&ShownDocument {
            logical,
            placed: &placed,
            scale,
        })
    }
}

impl ChartCtx<'_> {
    pub(crate) fn annotation_preview(&self, item: JsValue) -> Result<JsValue, JsValue> {
        let item = WindowedRenderer::web_parse_annotation(&json_text(&item, "annotation")?)?;
        let value = self.with_shown_document(|shown| {
            let placed = shown.annotation_preview(&item).map(|(canvas, document)| {
                (
                    annotation_preview_json(&canvas, 1.0),
                    document
                        .as_ref()
                        .map_or(serde_json::Value::Null, |d| annotation_preview_json(d, 1.0)),
                )
            });
            Ok(annotation_preview_value(&item, placed))
        })?;
        to_js(&value)
    }

    pub(crate) fn convert_annotation_anchor(
        &self,
        item: JsValue,
        anchor_kind: &str,
    ) -> Result<JsValue, JsValue> {
        let json = json_text(&item, "annotation")?;
        let kind = match anchor_kind {
            "Data" => renderer::AnchorKind::Data,
            "Ratio" => renderer::AnchorKind::Ratio,
            _ => {
                return Err(coded_error(
                    &format!("anchor kind must be \"Data\" or \"Ratio\", got {anchor_kind:?}"),
                    "anchor_kind",
                    [("accepted", JsValue::from(js_names(&["Data", "Ratio"])))],
                ));
            }
        };
        let item = WindowedRenderer::web_parse_annotation(&json)?;
        let converted = self.with_shown_document(|shown| {
            item.converted_anchors(&shown.annotation_space(), kind)
                .ok_or_else(|| {
                    coded_error(
                        &format!(
                            "an anchor of this {} has no position on the chart as drawn, so it \
                             cannot be expressed as {anchor_kind}",
                            annotation_kind_name(&item.kind)
                        ),
                        "anchor_unplaceable",
                        [],
                    )
                })
        })?;
        to_js(&converted)
    }

    pub(crate) fn inspect_document_layout(
        &self,
        config: Option<JsValue>,
        surface_width: Option<f64>,
        surface_height: Option<f64>,
    ) -> Result<JsValue, JsValue> {
        let config_json = config
            .map(|config| json_text(&config, "config"))
            .transpose()?;
        let surface =
            crate::layout_surface(surface_width, surface_height).map_err(layout_query_error)?;
        let value = match (config_json, surface) {
            (None, None) => {
                self.with_shown_document(|shown| Ok(shown.layout_json(self.c.surface_size)))?
            }
            (None, Some(surface)) => crate::fitted_layout_json(self.chart_config()?, surface),
            (Some(json), surface) => crate::fitted_layout_json(
                &crate::layout_candidate(&json).map_err(layout_query_error)?,
                surface.unwrap_or(self.c.surface_size),
            ),
        };
        to_js(&value)
    }

    pub(crate) fn panel_at(&self, x: f32, y: f32) -> Result<JsValue, JsValue> {
        let value = self.with_shown_document(|shown| Ok(shown.panel_at_json(x, y)))?;
        to_js(&value)
    }

    pub(crate) fn data_area_rect(&self) -> Result<JsValue, JsValue> {
        let value = self.with_shown_document(|shown| {
            shown
                .data_area_json()
                .map_err(|why| coded_error(&why, "data_area", []))
        })?;
        to_js(&value)
    }

    pub(crate) fn legend_entry(&self, series_id: &str) -> Result<JsValue, JsValue> {
        let series = self.chart_series()?;
        let cfg = series
            .iter()
            .find(|cfg| cfg.series_id == series_id)
            .ok_or_else(|| {
                coded_error(
                    &format!("no series {series_id:?}"),
                    "series",
                    [("series_id", JsValue::from_str(series_id))],
                )
            })?;
        let config = self.chart_config()?;
        let row = renderer::config::series_legend_entry(
            cfg,
            config.colorbar.as_ref().map(|bar| &bar.colormap),
        );
        to_js(&row)
    }

    pub(crate) fn render_warnings(&self) -> Result<JsValue, JsValue> {
        let values = self
            .c
            .view
            .render_warnings()
            .iter()
            .map(render_warning_json)
            .collect::<Vec<_>>();
        to_js(&values)
    }
}

/// A colour argument (#499): `{ r, g, b, a }` or `null`. Anything else
/// throws `code` `code` naming the shape.
pub(crate) fn color_arg(value: &JsValue, code: &'static str) -> Result<Option<Color>, JsValue> {
    let text = json_text(value, "color")
        .map_err(|_| web_error(code, "the colour must be an { r, g, b, a } object or null"))?;
    crate::read_strict(&text, "color").map_err(|error| {
        coded_error(
            &format!("{text} is not a colour {{ r, g, b, a }} or null: {error}"),
            code,
            [],
        )
    })
}

/// A refused layout query as a JS `Error` with its `code` (#334).
fn layout_query_error(error: crate::LayoutQueryError) -> JsValue {
    coded_error(&error.message, error.code, [])
}

/// The layout `FiggyChart.inspectDocumentLayout(config)` reports for
/// a candidate config on a canvas whose surface is `surface_width` x
/// `surface_height` physical pixels, without a chart (#334): no renderer,
/// GPU device or surface is created, and the result is the JSON a chart
/// of that surface size reports for the same candidate: a canvas places
/// its document by its surface size alone, and the result's `scale` is
/// that fit. Refused with code `config_json` or `layout` as
/// `inspectDocumentLayout` refuses a candidate, and with `invalid_size`
/// for a dimension that is not a whole number of pixels from 1.
///
/// JS: `const layout = inspectConfigLayout(cfg, canvas.width, canvas.height);`
#[wasm_bindgen(js_name = inspectConfigLayout, unchecked_return_type = "FiggyDocumentLayout")]
pub fn inspect_config_layout(
    #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
    #[wasm_bindgen(js_name = surfaceWidth)] surface_width: f64,
    #[wasm_bindgen(js_name = surfaceHeight)] surface_height: f64,
) -> Result<JsValue, JsValue> {
    let value = crate::config_layout_json(
        &json_text(&config, "config")?,
        surface_width,
        surface_height,
    )
    .map_err(layout_query_error)?;
    to_js(&value)
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(crate) trait DecorationsPage {
    fn web_theme_names(&self) -> js_sys::Array;
    fn web_parse_annotation(json: &str) -> Result<renderer::Annotation, JsValue>;
}

impl DecorationsPage for WindowedRenderer<'static> {
    fn web_theme_names(&self) -> js_sys::Array {
        js_names(renderer::theme::ThemeFamily::NAMES)
    }

    fn web_parse_annotation(json: &str) -> Result<renderer::Annotation, JsValue> {
        let item: renderer::Annotation =
            crate::read_strict(json, "annotation").map_err(|error| {
                coded_error(
                    &format!("annotation is not an Annotation JSON value: {error}"),
                    "annotation_json",
                    [],
                )
            })?;
        item.validate().map_err(|error| {
            let kind = error.into_kind();
            coded_error(
                &format!("annotation is not valid: {kind}"),
                "annotation_invalid",
                [("rule", JsValue::from_str(&super::convert::rule_code(&kind)))],
            )
        })?;
        Ok(item)
    }
}

/// How `autoFitAll` began.
pub(crate) enum AutoFitBegin {
    Done,
    NeedsEngine,
    Ticket(renderer::AutoFitAllTicket),
}

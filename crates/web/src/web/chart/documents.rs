//! `FiggyChart`'s document: the config and series SSoT I/O and the
//! legacy document calls.

use super::*;

impl ChartCtx<'_> {
    // ---- SSoT I/O ----
    //
    // The whole option tree (`Config`) is plain data; these round-trip it
    // as JSON so a host can read it, edit anything — axis scale, tick
    // shape/length, colors, fonts, label text — and hand it back. The
    // standard flow: auto-fit first, then refine via the SSoT.
    // Full schema reference: crates/web/SCHEMA.md.

    pub(crate) fn get_config(&self) -> Result<JsValue, JsValue> {
        to_js(self.chart_config()?)
    }

    pub(crate) fn get_config_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.chart_config()?).map_err(js_err)
    }

    pub(crate) fn set_config(&mut self, config: JsValue) -> Result<(), JsValue> {
        self.set_config_value(from_js(&config, "config")?)
    }

    pub(crate) fn set_config_json(&mut self, text: &str) -> Result<(), JsValue> {
        self.set_config_value(serde_json::from_str(text).map_err(js_err)?)
    }

    pub(crate) fn get_series(&self) -> Result<JsValue, JsValue> {
        to_js(self.chart_series()?)
    }

    pub(crate) fn get_series_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.chart_series()?).map_err(js_err)
    }

    pub(crate) fn set_series(&mut self, series: JsValue) -> Result<(), JsValue> {
        self.set_series_value(from_js(&series, "series")?)
    }

    pub(crate) fn set_series_json(&mut self, text: &str) -> Result<(), JsValue> {
        self.set_series_value(serde_json::from_str(text).map_err(js_err)?)
    }
}

impl ChartCtx<'_> {
    /// The document edit of `setConfig` and `setConfigJson`.
    pub(crate) fn set_config_value(
        &mut self,
        mut new_cfg: renderer::Config,
    ) -> Result<(), JsValue> {
        let series = self.chart_series()?.to_vec();
        let legend_content_changed = self.follow_config_legend(&mut new_cfg, &series)?;
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(js_err)?;
        let annotations_replaced = self.annotations_replaced_by(&new_cfg)?;
        self.replace_chart_config(new_cfg)?;
        if annotations_replaced {
            self.set_selected_annotation(None);
        }
        if legend_content_changed {
            self.c.legend_auto_managed = false;
        }
        Ok(())
    }

    /// The series edit of `setSeries` and `setSeriesJson`.
    pub(crate) fn set_series_value(
        &mut self,
        new_series: Vec<SeriesConfig>,
    ) -> Result<(), JsValue> {
        for cfg in &new_series {
            self.renderer.web_ensure_columns_exist(cfg)?;
        }
        self.renderer
            .preflight_chart_styles(&new_series)
            .map_err(js_err)?;
        let mut config = self.chart_config()?.clone();
        if self.c.legend_auto_managed {
            follow_series_legend(&mut config, &new_series);
        }
        let new_len = new_series.len();
        self.replace_chart_state(config, new_series)?;
        self.c.color_seq = new_len.max(self.c.color_seq);
        Ok(())
    }
}

/// A Feynman diagram is fixed where it is first drawn (#234): the wrapper
/// commits the layout of every unplaced vertex as the series is
/// registered, so `getSeries` returns placed coordinates.
pub(in crate::web) fn place_feynman_vertices(series: &mut [SeriesConfig]) -> Result<(), JsValue> {
    for item in series {
        if let Some(diagram) = item.render_type.feynman_mut() {
            #[cfg(feature = "feynman")]
            diagram.place_vertices().map_err(js_err)?;
            #[cfg(not(feature = "feynman"))]
            {
                let _ = diagram;
                return Err(js_err(renderer::RuleKind::FeatureDisabled {
                    feature: "feynman".into(),
                }));
            }
        }
    }
    Ok(())
}

/// An auto-managed legend after the series become `new_series`, as
/// `setSeries` keeps it: entries pair with series by the series their
/// symbol names (a symbol that names none pairs by position); the entries
/// whose series is gone drop, the rest are restyled, and each labeled
/// series without an entry gets one.
pub(in crate::web) fn follow_series_legend(
    config: &mut renderer::Config,
    new_series: &[SeriesConfig],
) {
    let colormap = config.colorbar.as_ref().map(|bar| &bar.colormap);
    let content = &mut config.legend.content;
    for index in (0..renderer::config::legend_entry_count(content)).rev() {
        let kept = match renderer::config::legend_entry_series_id(content, index) {
            Some(series_id) => new_series.iter().any(|cfg| cfg.series_id == series_id),
            None => index < new_series.len(),
        };
        if !kept {
            renderer::config::remove_legend_entry(content, index);
        }
    }
    renderer::config::update_legend_symbols_preserving_text(content, new_series, colormap);
    for cfg in new_series {
        if let Some(label) = &cfg.label
            && renderer::config::legend_entry_of_series(content, new_series, &cfg.series_id)
                .is_none()
        {
            renderer::config::append_legend_entry_rich(
                content,
                renderer::config::series_symbol_segments(cfg, colormap),
                label.segments.clone(),
            );
        }
    }
    config.legend.visible = !config.legend.content.segments.is_empty();
}

impl ChartCtx<'_> {
    pub(crate) fn set_categorical_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let (json, options) = document_call_text(FAMILY, &document, options)?;
        let json = json.as_str();
        const FAMILY: &str = "categorical";
        // Its series are bars, which this build leaves out (#620).
        if cfg!(not(feature = "bar")) {
            return Err(js_err(renderer::RuleKind::FeatureDisabled {
                feature: "bar".into(),
            }));
        }
        let (document, policy) =
            read_document_call::<renderer::CategoricalChart>(FAMILY, json, options)?;
        let (converted, report) = self.convert_document_call(FAMILY, &document, &policy)?;
        let (config, series, uploads, _) = converted;
        let horizontal = config
            .bar_groups()
            .as_ref()
            .is_some_and(|g| g.direction == renderer::CategoryBarDirection::Horizontal);
        self.replace_document(FAMILY, config, series, &uploads, |pool, config, series| {
            // Fit the value axis to the bars and round it to nice ticks. A
            // range fit resets the label format, so the document's is put
            // back.
            let format = if horizontal {
                config.bottom_x.label_style.format.clone()
            } else {
                config.left_y.label_style.format.clone()
            };
            let mut fitted = renderer::Chart::new(config);
            fitted
                .auto_fit_layer_union(pool, renderer::LayerRef::Base, series, 0.0)
                .map_err(js_err)?;
            let mut config = fitted.config().clone();
            let value = if horizontal {
                &mut config.bottom_x
            } else {
                &mut config.left_y
            };
            value.label_style.format = format;
            let (min, max) = (value.min, value.max);
            // A fitted range that ticks cannot round (`TickError`: empty,
            // non-finite or non-positive on a log axis) keeps the fit as it is.
            if value.auto_ticks(min, max, 5).is_ok() {
                let fitted = value.clone();
                let twin = if horizontal {
                    &mut config.top_x
                } else {
                    &mut config.right_y
                };
                twin.min = fitted.min;
                twin.max = fitted.max;
                twin.major_spacing = fitted.major_spacing;
                twin.minor_count = fitted.minor_count;
            }
            Ok(config)
        })?;
        parse_text(&report)
    }

    pub(crate) fn set_boxplot_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let (json, options) = document_call_text(FAMILY, &document, options)?;
        let json = json.as_str();
        const FAMILY: &str = "boxplot";
        // Its series are bars, which this build leaves out (#620).
        if cfg!(not(feature = "bar")) {
            return Err(js_err(renderer::RuleKind::FeatureDisabled {
                feature: "bar".into(),
            }));
        }
        let (document, policy) =
            read_document_call::<renderer::BoxPlotChart>(FAMILY, json, options)?;
        let (converted, report) = self.convert_document_call(FAMILY, &document, &policy)?;
        let (config, series, uploads, _) = converted;
        let horizontal = document.direction == renderer::legacy::BoxPlotDirection::Horizontal;
        let fit_range = document.value_range.is_none();
        self.replace_document(FAMILY, config, series, &uploads, |pool, config, series| {
            if !fit_range {
                return Ok(config);
            }
            let format = if horizontal {
                config.bottom_x.label_style.format.clone()
            } else {
                config.left_y.label_style.format.clone()
            };
            let mut fitted = renderer::Chart::new(config);
            fitted
                .auto_fit_layer_union(pool, renderer::LayerRef::Base, series, 0.1)
                .map_err(js_err)?;
            let mut config = fitted.config().clone();
            let value = if horizontal {
                &mut config.bottom_x
            } else {
                &mut config.left_y
            };
            value.label_style.format = format;
            let (min, max) = (value.min, value.max);
            // A fitted range that ticks cannot round (`TickError`: empty,
            // non-finite or non-positive on a log axis) keeps the fit as it is.
            if value.auto_ticks(min, max, 5).is_ok() {
                let fitted = value.clone();
                let twin = if horizontal {
                    &mut config.top_x
                } else {
                    &mut config.right_y
                };
                twin.min = fitted.min;
                twin.max = fitted.max;
                twin.major_spacing = fitted.major_spacing;
                twin.minor_count = fitted.minor_count;
            }
            Ok(config)
        })?;
        parse_text(&report)
    }

    pub(crate) fn set_radar_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let (json, options) = document_call_text(FAMILY, &document, options)?;
        let json = json.as_str();
        const FAMILY: &str = "radar";
        // Its series are radar polygons, which this build leaves out (#620).
        if cfg!(not(feature = "radial")) {
            return Err(js_err(renderer::RuleKind::FeatureDisabled {
                feature: "radial".into(),
            }));
        }
        let (document, policy) = read_document_call::<renderer::RadarChart>(FAMILY, json, options)?;
        let (converted, report) = self.convert_document_call(FAMILY, &document, &policy)?;
        let (config, series, uploads, _) = converted;
        let fit_range = document.value_range.is_none();
        let ring_spacing = document.ring_spacing;
        self.replace_document(FAMILY, config, series, &uploads, |pool, config, series| {
            if !fit_range {
                return Ok(config);
            }
            // Fit the radius axis to the values, from zero when none is
            // negative, and round it to nice ticks. A range fit resets the
            // label format, so the document's is put back.
            let format = config.left_y.label_style.format.clone();
            let mut fitted = renderer::Chart::new(config);
            fitted
                .auto_fit_layer_union(pool, renderer::LayerRef::Base, series, 0.0)
                .map_err(js_err)?;
            let mut config = fitted.config().clone();
            let radius = &mut config.left_y;
            radius.label_style.format = format;
            let min = if radius.min >= 0.0 { 0.0 } else { radius.min };
            let max = radius.max;
            // A fitted range that ticks cannot round (`TickError`: empty,
            // non-finite or non-positive on a log axis) keeps the fit as it is.
            if radius.auto_ticks(min, max, 5).is_ok()
                && let Some(spacing) = ring_spacing
            {
                radius.major_spacing = spacing;
            }
            Ok(config)
        })?;
        parse_text(&report)
    }
}

/// The id prefixes of the columns the legacy document calls register: a
/// column the replaced series read under one of them belongs to the
/// replaced document (#311).
const DOCUMENT_ID_PREFIXES: [&str; 3] = ["categorical.", "boxplot.", "radar."];

/// The borrowed adapters one document upload reads through (#311): none for
/// a plain column, which is its own source, the nine record fields of a box
/// plot series, or its outlier values and offsets.
enum DocumentAdapters<'a> {
    Column,
    Record([renderer::BoxColumn<'a>; 9]),
    Outliers([renderer::BoxColumn<'a>; 2]),
}

/// `error` with the document replace stage it failed at (#311): the message
/// names the family and the stage, and the `Error` carries `stage`; the
/// `code` and byte fields of a registration error stay on it.
pub(in crate::web) fn document_stage_error(family: &str, stage: &str, error: JsValue) -> JsValue {
    use wasm_bindgen::JsCast;
    let cause = match error.dyn_ref::<js_sys::Error>() {
        Some(error) => String::from(error.message()),
        None => error
            .as_string()
            .unwrap_or_else(|| "an error that is not a string".to_owned()),
    };
    let message = format!("{family} document {stage} failed: {cause}");
    let object = match error.dyn_into::<js_sys::Error>() {
        Ok(object) => {
            object.set_message(&message);
            object
        }
        Err(_) => js_sys::Error::new(&message),
    };
    with_stage_fields(
        object,
        "document_failed",
        [("stage", JsValue::from_str(stage))],
    )
}

/// The JSON text of a `set_*_document` call's document and options
/// objects (#499).
fn document_call_text(
    family: &str,
    document: &JsValue,
    options: Option<JsValue>,
) -> Result<(String, Option<String>), JsValue> {
    let validate = |error| document_stage_error(family, "validate", error);
    let json = json_text(document, "document").map_err(validate)?;
    let options = options
        .map(|options| json_text(&options, "options"))
        .transpose()
        .map_err(validate)?;
    Ok((json, options))
}

/// The legacy document of a `set_*_document` call and its loss policy
/// (#334), read before anything else: options that are not
/// `{"refuse"?: [path, ...] | "any"}` reject at `"validate"` with `code`
/// `"invalid_options"`, a document that does not parse or breaks its rules
/// at `"validate"` as before.
fn read_document_call<D: crate::LegacyDocument>(
    family: &str,
    json: &str,
    options: Option<String>,
) -> Result<(D, crate::LossPolicy), JsValue> {
    let validate = |error| document_stage_error(family, "validate", document_error(error));
    let policy = crate::LossPolicy::parse(options.as_deref()).map_err(validate)?;
    let document = D::read(json).map_err(validate)?;
    Ok((document, policy))
}

impl ChartCtx<'_> {
    /// The one conversion a `set_*_document` call installs (#334):
    /// `document` converted on this chart's chart area
    /// (`Config::from_*_with_report_in`, as `convert_*_document` with that
    /// `chart_area` converts it), with its report JSON, the call's return
    /// value. When `policy` refuses a note, rejects at `"validate"` with
    /// `code` `"conversion_loss"` and the refused notes as `notes` (an
    /// array of `{path, kind, reason}`), before anything is installed.
    fn convert_document_call<'d, D: crate::LegacyDocument>(
        &self,
        family: &str,
        document: &'d D,
        policy: &crate::LossPolicy,
    ) -> Result<(renderer::ConvertedDocument<'d>, String), JsValue> {
        let validate = |error| document_stage_error(family, "validate", error);
        let chart_area = self.chart_config().map_err(validate)?.chart_area.clone();
        let converted = document.convert_in(Some(&chart_area));
        match crate::document_apply(&converted, policy).map_err(|e| validate(document_error(e)))? {
            crate::DocumentApply::Report(report) => Ok((converted, report)),
            crate::DocumentApply::Refused(notes) => {
                let notes = js_sys::JSON::parse(&notes).map_err(validate)?;
                let paths = converted
                    .3
                    .notes
                    .iter()
                    .filter(|note| policy.refuses(note))
                    .fold(String::new(), |mut paths, note| {
                        if !paths.is_empty() {
                            paths.push_str(", ");
                        }
                        paths.push_str(&note.path);
                        paths
                    });
                Err(validate(coded_error(
                    &format!("the conversion would drop or change refused fields: {paths}"),
                    "conversion_loss",
                    [("notes", notes)],
                )))
            }
        }
    }
}

impl ChartCtx<'_> {
    /// Replace the chart with a converted legacy document atomically (#311),
    /// in one renderer transaction
    /// (`ChartMut::begin_replace_sources`): validate the candidate
    /// (styles and ids), then upload its columns, records and ragged columns
    /// under the documented ids, fit (`fit` receives the candidate pool, the
    /// candidate config and series), remove the previous document's columns
    /// that the new one does not reuse, and swap the config and series, all
    /// in one commit. Every failure leaves the chart, its columns and its
    /// selection as they were; the error names the stage.
    fn replace_document<'a>(
        &mut self,
        family: &'static str,
        config: renderer::Config,
        series: Vec<SeriesConfig>,
        uploads: &[renderer::SeriesUpload<'a>],
        fit: impl FnOnce(
            &renderer::ColumnPool,
            renderer::Config,
            &[SeriesConfig],
        ) -> Result<renderer::Config, JsValue>,
    ) -> Result<(), JsValue> {
        use renderer::{BatchSource, ColumnSource, UploadValues};
        use wasm_bindgen::JsCast;
        let validate = |error: JsValue| document_stage_error(family, "validate", error);

        // ---- validate: the chart, the styles, then the ids ----
        // A document opens on the general chart; a monotonic document shown
        // instead ends with the commit (#271), so it must still be there.
        #[cfg(feature = "monotonic")]
        if let Some(id) = self.c.monotonic {
            self.renderer
                .monotonic_chart_ref(id)
                .map(|chart| chart.config())
                .map_err(|e| validate(js_err(e)))?;
        }
        self.renderer
            .preflight_chart_styles(&series)
            .map_err(|e| validate(js_err(e)))?;
        for upload in uploads {
            if let Some(conflict) = self
                .renderer
                .web_document_id_conflict(&upload.column, &upload.values)
            {
                return Err(validate(web_error("duplicate_id", conflict)));
            }
        }
        // The previous document's columns the new one does not reuse: every
        // id under a document prefix that the replaced series of the general
        // chart read.
        let mut uploaded = std::collections::HashSet::new();
        uploaded
            .try_reserve(uploads.len())
            .map_err(|e| validate(js_err(e)))?;
        uploaded.extend(uploads.iter().map(|upload| upload.column.as_str()));
        let mut stale: Vec<String> = Vec::new();
        for item in self
            .renderer
            .chart(self.c.chart_id)
            .map(|chart| chart.series())
            .map_err(|e| validate(js_err(e)))?
        {
            let outliers = item
                .render_type
                .box_plot()
                .and_then(|b| b.outliers.as_deref());
            for id in [
                Some(item.x_column.as_str()),
                Some(item.y_column.as_str()),
                outliers,
            ]
            .into_iter()
            .flatten()
            {
                let document_column = DOCUMENT_ID_PREFIXES
                    .iter()
                    .any(|prefix| id.starts_with(prefix));
                if document_column
                    && !uploaded.contains(id)
                    && self.renderer.web_document_id_in_use(id)
                {
                    stale.try_reserve(1).map_err(|e| validate(js_err(e)))?;
                    stale.push(id.to_owned());
                }
            }
        }
        drop(uploaded);
        stale.sort_unstable();
        stale.dedup();
        let mut removals: Vec<&str> = Vec::new();
        removals
            .try_reserve_exact(stale.len())
            .map_err(|e| validate(js_err(e)))?;
        removals.extend(stale.iter().map(String::as_str));

        // The uploads, borrowed from the document through its adapters.
        let mut adapters = Vec::new();
        adapters
            .try_reserve_exact(uploads.len())
            .map_err(|e| validate(js_err(e)))?;
        for upload in uploads {
            adapters.push(match &upload.values {
                UploadValues::BoxRecord(_) => {
                    DocumentAdapters::Record(upload.values.box_fields().ok_or_else(|| {
                        validate(web_error("internal", "a box plot record upload has fields"))
                    })?)
                }
                UploadValues::BoxOutliers(_) => {
                    let (values, offsets) = upload.values.box_outliers().ok_or_else(|| {
                        validate(web_error(
                            "internal",
                            "a box plot outlier upload has values",
                        ))
                    })?;
                    DocumentAdapters::Outliers([values, offsets])
                }
                _ => DocumentAdapters::Column,
            });
        }
        // Each field names itself (#160): the record is paired by name, never
        // by the position of the schema's entries.
        let mut fields: Vec<[(&str, &dyn ColumnSource); 9]> = Vec::new();
        fields
            .try_reserve_exact(
                adapters
                    .iter()
                    .filter(|adapter| matches!(adapter, DocumentAdapters::Record(_)))
                    .count(),
            )
            .map_err(|e| validate(js_err(e)))?;
        for adapter in &adapters {
            if let DocumentAdapters::Record(columns) = adapter {
                fields.push(std::array::from_fn(|k| {
                    (
                        renderer::BoxField::ALL[k].name(),
                        &columns[k] as &dyn ColumnSource,
                    )
                }));
            }
        }
        let mut batch: Vec<(&str, BatchSource<'_>)> = Vec::new();
        batch
            .try_reserve_exact(uploads.len())
            .map_err(|e| validate(js_err(e)))?;
        let mut records = fields.iter();
        for (upload, adapter) in uploads.iter().zip(&adapters) {
            let source = match adapter {
                DocumentAdapters::Column => BatchSource::Column(&upload.values),
                DocumentAdapters::Record(_) => BatchSource::Record(renderer::RecordSource {
                    schema: renderer::BOX_PLOT_RECORD,
                    fields: records.next().ok_or_else(|| {
                        validate(web_error("internal", "a box plot record has its fields"))
                    })?,
                }),
                DocumentAdapters::Outliers([values, offsets]) => {
                    BatchSource::Ragged(renderer::RaggedSource { values, offsets })
                }
            };
            batch.push((upload.column.as_str(), source));
        }

        // As `ChartMut::set_state` does: the shader set the document needs
        // (polar coordinates for a radar) is admitted before it is installed,
        // so its pipelines compile from the start (#299). The fit changes
        // only ranges and ticks, never what decides the set.
        self.renderer.require_shaders_for(&config);

        // ---- upload, fit and the plan, in one transaction ----
        // The fit's own error, and whether it ran: an error after it is the
        // commit stage's (the series checks, the chart plan, the picker).
        let mut fit_error = None;
        let mut fitted = false;
        let count = series.len();
        let guard = self.renderer.chart_mut(self.c.chart_id).and_then(|chart| {
            chart.begin_replace_sources(&batch, &removals, |pool| {
                match fit(pool, config, &series) {
                    Ok(config) => {
                        fitted = true;
                        Ok((config, series))
                    }
                    Err(error) => {
                        fit_error = Some(error);
                        // Never reported: the stage error below carries the
                        // fit's own.
                        Err(renderer::FiggyError::Internal {
                            invariant: "the document fit failed",
                        })
                    }
                }
            })
        });
        let guard = match guard {
            Ok(guard) => guard,
            Err(error) => {
                return Err(match fit_error {
                    Some(error) => document_stage_error(family, "fit", error),
                    None if fitted => document_stage_error(family, "commit", js_err(error)),
                    None => {
                        document_stage_error(family, "upload", column_registration_error(error))
                    }
                });
            }
        };

        // ---- commit: columns, removals, config and series at once ----
        guard.commit();
        // The document wrote its own legend.
        self.c.legend_auto_managed = false;
        self.c.color_seq = count.max(self.c.color_seq);
        // Nothing below fails but for a broken invariant: the monotonic
        // chart was checked before the transaction and only this call
        // removes it, and the hit map reads the chart the commit just
        // wrote. Such a failure is reported as an internal error, not as a
        // stage: the new document is shown by then.
        let internal = |what: &str, error: JsValue| {
            web_error(
                "internal",
                format!(
                    "internal error after the {family} document was committed: {what}: {}",
                    error
                        .dyn_ref::<js_sys::Error>()
                        .map(|error| String::from(error.message()))
                        .or_else(|| error.as_string())
                        .unwrap_or_default()
                ),
            )
        };
        // A monotonic document shown instead of the general chart ends: the
        // document replaces what the chart shows (#271).
        #[cfg(feature = "monotonic")]
        if let Some(id) = self.c.monotonic.take() {
            self.renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(|error| internal("ending the monotonic chart", js_err(error)))?;
            // The general chart is placed on the surface as it is now: a
            // resize made while the monotonic chart was shown moved only it.
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_display(Some(self.c.surface_size)))
                .map_err(|error| internal("placing the chart", js_err(error)))?;
            self.c.view_dirty = true;
        }
        // The document brought its own annotations: no index of the
        // previous list names one of them.
        self.set_selected_annotation(None);
        self.sync_hitmap()
            .map_err(|error| internal("rebuilding the hit map", error))
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait DocumentsPage {
    fn web_document_id_in_use(&self, id: &str) -> bool;
    fn web_document_id_conflict(
        &self,
        id: &str,
        values: &renderer::UploadValues<'_>,
    ) -> Option<String>;
}

impl DocumentsPage for WindowedRenderer<'static> {
    fn web_document_id_in_use(&self, id: &str) -> bool {
        let pool = self.pool();
        self.logical_column(id).is_some()
            || pool.record(id).is_some()
            || pool.ragged(id).is_some()
            || pool.triangles(id).is_some()
    }

    fn web_document_id_conflict(
        &self,
        id: &str,
        values: &renderer::UploadValues<'_>,
    ) -> Option<String> {
        use renderer::{LogicalColumn, UploadValues};
        let pool = self.pool();
        let held = if let Some(LogicalColumn::Streamed(_)) = self.logical_column(id) {
            "a streamed column"
        } else if pool.record(id).is_some() {
            "a record"
        } else if pool.ragged(id).is_some() {
            "a ragged column"
        } else if pool.triangles(id).is_some() {
            "a triangle index column"
        } else if pool.slot(id).is_some() {
            "a column"
        } else {
            return None;
        };
        let wanted = match values {
            UploadValues::BoxRecord(_) => "a record",
            UploadValues::BoxOutliers(_) => "a ragged column",
            _ => "a column",
        };
        (held != wanted).then(|| {
            format!(
                "the id {id} holds {held}, and the document uploads {wanted} under it; \
                 remove it before opening the document"
            )
        })
    }
}

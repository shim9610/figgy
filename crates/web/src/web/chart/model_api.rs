//! Model calls that need no chart: config defaults, validation and
//! normalization, legacy document conversion and draw style specs.

use super::*;

/// Parameter metadata for one `draw_style` mode — an array of
/// `{key, min, max, default, integer}`. Ranges are the RECOMMENDED
/// slider spans (the SSoT accepts values beyond them; the renderer
/// applies only safety guards), and they come from the model crate, so
/// hosts never hardcode them.
///
/// JS: `const specs = drawStyleParamSpecs("constellation");`
/// Valid modes: `drawStyleModes()`.
#[wasm_bindgen(js_name = drawStyleParamSpecs, unchecked_return_type = "FiggyDrawStyleParamSpec[]")]
pub fn draw_style_param_specs(mode: &str) -> Result<JsValue, JsValue> {
    let specs = renderer::config::DrawStyle::param_specs_for_mode(mode).ok_or_else(|| {
        web_error(
            "invalid_argument",
            format!(
                "unknown draw_style mode {mode:?} (valid: {})",
                renderer::config::DrawStyle::mode_tags().join(", ")
            ),
        )
    })?;
    to_js(specs)
}

/// A rich text from TeX (`RichText::from_tex`, #45): text with `$…$` or
/// `\(…\)` math spans, as a `RichText` object for any title, axis
/// title, legend, label or annotation text of `setConfig` / `setSeries`.
/// `options` is `{ fontSize, font?, color? }` (#499): the size in logical
/// pixels, the font family (`""`, the default, is the renderer's) and the
/// colour (`{ r, g, b, a }`, default opaque black). Errors name the TeX
/// byte range (`code` `"invalid_tex"`); options that are not this object
/// throw `code` `"invalid_options"`.
///
/// JS: `cfg.chart_title.text = richTextFromTex("$E = mc^2$", { fontSize: 16 });`
#[wasm_bindgen(js_name = richTextFromTex, unchecked_return_type = "FiggyRichText")]
pub fn rich_text_from_tex(
    tex: &str,
    #[wasm_bindgen(unchecked_param_type = "FiggyTexOptions")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options: crate::TexOptions = serde_json::from_str(&json_text(&options, "options")?)
        .map_err(|error| web_error("invalid_options", format!("TeX options: {error}")))?;
    let renderer::Color { r, g, b, a } = options.color;
    let text = crate::rich_text_json_from_tex(tex, options.font_size, &options.font, [r, g, b, a])
        .map_err(|error| web_error("invalid_tex", error))?;
    parse_text(&text)
}

/// `layout::auto_layout` (#44) on a config JSON: the config with axis
/// margins, axis title offsets and tick-label formats chosen so its tick
/// labels, titles, legend and colourbar do not overlap, as the renderer
/// draws them. Pure: it reads only the JSON and the text measure and
/// changes no chart; apply the result with `setConfig`. Call it again after
/// an auto-fit or a zoom, which reset a linear axis to decimal labels.
/// Errors are JSON errors.
///
/// JS: `chart.setConfig(autoLayout(chart.getConfig()));`
///
/// Lengths in the config are document logical pixels.
#[wasm_bindgen(js_name = autoLayout, unchecked_return_type = "FiggyConfig")]
pub fn auto_layout(
    #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    let text = crate::auto_layout_json(&json_text(&config, "config")?)
        .map_err(|error| web_error("json", error))?;
    parse_text(&text)
}

// ------------------------------------------------------------------
// The model API for editors (#314): pure functions of JSON that need no
// chart, no canvas and no GPU.
// ------------------------------------------------------------------

/// The default config (`default::default_config`) as an object: the
/// document a new chart starts from, for an editor to fill in. Its
/// `chart_area` is a placeholder the host sets.
///
/// JS: `const config = defaultConfig();`
#[wasm_bindgen(js_name = defaultConfig, unchecked_return_type = "FiggyConfig")]
pub fn default_config() -> Result<JsValue, JsValue> {
    parse_text(&crate::default_config_json().map_err(|error| web_error("json", error))?)
}

/// The default config for a chart of the series list `series`
/// (`default::config_for_series`, #357) as an object: `defaultConfig()` in the
/// frame the series' family draws by default. A chart that draws a Feynman
/// series has no axes, grid or tick labels (`AxisPreset::Hidden`), one that
/// draws an energy-level series takes the Grotrian frame, one that draws a
/// range link series takes the timeline frame (`default_timeline_config`),
/// and every other list gives `defaultConfig()`. The frame is chosen here, once: an
/// `applyAxisPreset` or `setConfig` afterwards keeps the host's choice.
/// Throws for a series list that does not parse.
///
/// JS: `const config = defaultConfigForSeries(series);`
#[wasm_bindgen(js_name = defaultConfigForSeries, unchecked_return_type = "FiggyConfig")]
pub fn default_config_for_series(
    #[wasm_bindgen(unchecked_param_type = "FiggySeriesConfig[]")] series: JsValue,
) -> Result<JsValue, JsValue> {
    let text = crate::default_config_for_series_json(&json_text(&series, "series")?)
        .map_err(|error| web_error("json", error))?;
    parse_text(&text)
}

/// Check a config and, when given, a series list against the
/// chart rules (`Config::validate_chart`, then `Config::validate_series`)
/// without a chart. Returns `{"valid": bool, "errors": [..]}`; it does not
/// throw for a refused document. An error is `{stage, path, field,
/// series_id, series_index, code, message}`: `stage` is `"parse"`,
/// `"chart"` or `"series"`; `path` names the field (`"bottom_x"`,
/// `"colorbar.axis"`, `"series[2]"`, or `"config"` / `"series"` for a
/// value that does not read as one, which adds `line` and `column`); `code` is the
/// rule's code, as on the `Error`s `setConfig` throws (`"json"` for a
/// parse error). The rules stop at the first refusal, so `errors` holds at
/// most one. What needs the column pool (registered columns, lengths, GPU
/// limits) is checked by `setConfig` / `setSeries` only.
///
/// JS: `const { valid, errors } = validateConfig(cfg, series);`
#[wasm_bindgen(js_name = validateConfig, unchecked_return_type = "FiggyValidationReport")]
pub fn validate_config(
    #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FiggySeriesConfig[]")] series: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let series = series
        .map(|series| json_text(&series, "series"))
        .transpose()?;
    let text = crate::validate_config_json(&json_text(&config, "config")?, series.as_deref())
        .map_err(|error| web_error("json", error))?;
    parse_text(&text)
}

/// A config in its normalized form: read and written back, so an
/// omitted optional field takes its documented default, a field at its
/// default is written as the renderer writes it, and the document carries
/// its `version` (#499). Numbers keep every bit. Throws the JSON error
/// (`code` `"json"`) when the value is not a config; a config that reads
/// but breaks a rule is returned as it is (`validateConfig` checks it).
///
/// JS: `const canonical = normalizeConfig(cfg);`
#[wasm_bindgen(js_name = normalizeConfig, unchecked_return_type = "FiggyConfig")]
pub fn normalize_config(
    #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    let text = crate::normalize_config_json(&json_text(&config, "config")?)
        .map_err(|error| web_error("json", error))?;
    parse_text(&text)
}

/// A legacy categorical bar document (`CategoricalChart` JSON) converted
/// without a chart (`Config::from_categorical_with_report_in`): `{config,
/// series, uploads, columns, notes}`. `uploads` describes each column to
/// register (`{column, role, len}`, without the values); `columns` names
/// the document series of each (`{series_id, role, column}`); `notes` lists
/// every field the document set that the chart does not carry
/// (`{path, kind: "dropped" | "changed", reason}`).
///
/// `options` is an optional object `{"chart_area"?: [x, y, width,
/// height]}` (#334): the chart area in whole logical pixels, as the chart's
/// `chart_area` (`getConfig().chart_area`). The conversion places the
/// config on it and fits an explicit `decorations.data_area` to it, so the
/// result is the report `setCategoricalDocument` returns on a chart of
/// that chart area: the same config, series and notes. Without it, the
/// config keeps the placeholder chart area (1000 x 800) and the data area
/// is fitted to that. A data area the layout cannot hold is noted as
/// dropped with the reason. Options that are not such an object, or that
/// name another field, throw an `Error` with `code` `"invalid_options"`.
/// Throws the JSON error, or the document rule (an `Error` with a `code`),
/// as `setCategoricalDocument` does.
///
/// JS: `const { config, series, notes } = convertCategoricalDocument(doc, { chart_area: chartAreaOfTheChart });`
#[wasm_bindgen(js_name = convertCategoricalDocument, unchecked_return_type = "FiggyConvertedDocument")]
pub fn convert_categorical_document(
    #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FiggyConvertOptions")] options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    convert_document::<renderer::CategoricalChart>(&document, options)
}

/// [`convertCategoricalDocument`] for any legacy family: the document
/// and options objects as text, converted, and the result as an object.
fn convert_document<D: crate::LegacyDocument>(
    document: &JsValue,
    options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let options = options
        .map(|options| json_text(&options, "options"))
        .transpose()?;
    let text =
        crate::convert_document_json::<D>(&json_text(document, "document")?, options.as_deref())
            .map_err(document_error)?;
    parse_text(&text)
}

/// A legacy box plot document (`BoxPlotChart` JSON) converted without a
/// chart (`Config::from_boxplot_with_report_in`), in the shape and with the
/// `options` `convertCategoricalDocument` takes. A record upload is
/// `{column, role: "box_record", rows, fields}` and an outlier upload
/// `{column, role: "box_outliers", len, groups}`.
///
/// JS: `const converted = convertBoxplotDocument(doc);`
#[wasm_bindgen(js_name = convertBoxplotDocument, unchecked_return_type = "FiggyConvertedDocument")]
pub fn convert_boxplot_document(
    #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FiggyConvertOptions")] options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    convert_document::<renderer::BoxPlotChart>(&document, options)
}

/// A legacy radar document (`RadarChart` JSON) converted without a chart
/// (`Config::from_radar_with_report_in`), in the shape and with the
/// `options` `convertCategoricalDocument` takes.
///
/// JS: `const converted = convertRadarDocument(doc);`
#[wasm_bindgen(js_name = convertRadarDocument, unchecked_return_type = "FiggyConvertedDocument")]
pub fn convert_radar_document(
    #[wasm_bindgen(unchecked_param_type = "object")] document: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FiggyConvertOptions")] options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    convert_document::<renderer::RadarChart>(&document, options)
}

/// Every valid `draw_style` mode tag, as an array of strings.
#[wasm_bindgen(js_name = drawStyleModes, unchecked_return_type = "string[]")]
pub fn draw_style_modes() -> Result<JsValue, JsValue> {
    to_js(renderer::config::DrawStyle::mode_tags())
}

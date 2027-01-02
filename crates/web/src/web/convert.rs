//! Error and value conversions shared by the JS API: `JsValue` errors,
//! safe-integer checks and the `ColorCycle` preset mirror.

use super::*;

/// An error the JS API throws (#499): always an `Error` whose `message` is
/// the sentence and whose `code` is a stable snake_case string a host
/// branches on without parsing the text. A rule refusal (#215) takes its
/// rule's code ([`rule_code`]); every other source names its own. Extra
/// fields on the `Error` are snake_case too.
pub(crate) trait JsErrorSource: std::fmt::Display {
    /// The snake_case `code` the thrown `Error` carries.
    fn code(&self) -> std::borrow::Cow<'static, str>;

    /// The thrown value. A source with extra fields overrides it.
    fn into_js(self) -> JsValue
    where
        Self: Sized,
    {
        coded_error(&self.to_string(), &self.code(), [])
    }
}

/// The snake_case code of a rule refusal: [`renderer::RuleKind::code`]
/// (the variant name) in snake case.
pub(crate) fn rule_code(kind: &renderer::RuleKind) -> std::borrow::Cow<'static, str> {
    crate::rule_code(kind).into()
}

/// The code of a renderer error, by variant (#499). A rule refusal takes
/// its rule's code; a memory refusal the codes of
/// [`column_registration_error`].
pub(crate) fn figgy_error_code(error: &renderer::FiggyError) -> std::borrow::Cow<'static, str> {
    use renderer::FiggyError as E;
    let code = match error {
        E::InvalidConfig { kind, .. } | E::InvalidSeriesConfig { kind, .. } => {
            return rule_code(kind);
        }
        E::Pool(pool) => alloc_error_code(pool),
        E::GpuPick(_) => "gpu_pick",
        E::GpuExtent(_) => "gpu_extent",
        E::Radial(radial) => return radial.code(),
        #[cfg(feature = "map")]
        E::Map(renderer::MapError::Link(_)) => "map_link",
        E::PipelineFailed(_) => "pipeline_failed",
        E::UnknownExportFormat { .. } => "unknown_export_format",
        E::WriteFailed { .. } => "write_failed",
        E::InvalidChartArea { .. } => "invalid_chart_area",
        E::RasterWrapFailed { .. } => "raster_wrap_failed",
        E::AdapterUnavailable => "adapter_unavailable",
        E::DeviceCreationFailed { .. } => "device_creation_failed",
        E::SurfaceCreationFailed { .. } => "surface_creation_failed",
        E::SurfaceConfigurationFailed { .. } => "surface_configuration_failed",
        E::SurfaceAcquireFailed { .. } => "surface_acquire_failed",
        E::UnsupportedSurfaceFormat { .. } => "unsupported_surface_format",
        E::GpuResourceLimit { .. } => "device_limit",
        E::GpuResourceAllocationFailed { .. } | E::StateAllocationFailed { .. } => {
            "allocation_failed"
        }
        E::UnknownColumn { .. } => "unknown_column",
        E::ColumnNotResident { .. } => "column_not_resident",
        E::InvalidStreamSource { .. } => "invalid_stream_source",
        E::InvalidColumnUpload { .. } => "invalid_column_upload",
        E::ReservedColumnId { .. } => "reserved_column_id",
        E::UnknownChart { .. } => "unknown_chart",
        E::NotPrepared { .. } => "not_prepared",
        E::CounterExhausted { .. } => "counter_exhausted",
        E::StaleStateToken { .. } => "stale_state_token",
        E::StaleHandle { .. } => "stale_handle",
        E::ColumnIndexOutOfRange { .. } => "column_index_out_of_range",
        E::StalePreparedFrame { .. } => "stale_prepared_frame",
        E::Internal { .. } => "internal",
        E::GpuValidation { .. } => "gpu_validation",
        E::InvalidFont { .. } => "invalid_font",
        E::NoFont { .. } => "no_font",
        E::DeviceLost { .. } => "device_lost",
        E::PollThreadStartFailed { .. } => "poll_thread_start_failed",
        E::MonotonicSourceRequired { .. } => "monotonic_source_required",
        E::VectorDataUnsupported { .. } => "vector_data_unsupported",
        E::FontEmbeddingRestricted { .. } => "font_embedding_restricted",
        E::VectorTextUnsupported { .. } => "vector_text_unsupported",
        E::InvalidPaperSize { .. } => "invalid_paper_size",
        E::Monotonic { .. } => "monotonic",
        E::UnknownMonotonicGroup { .. } => "unknown_monotonic_group",
        E::AsyncWaitUnavailable => "async_wait_unavailable",
        #[allow(unreachable_patterns)]
        _ => "renderer_error",
    };
    code.into()
}

/// The code of a column pool refusal.
fn alloc_error_code(error: &AllocError) -> &'static str {
    match error {
        AllocError::OutOfSpace { .. } => "pool_space",
        AllocError::BudgetExceeded { .. } => "budget_exceeded",
        AllocError::ResourceLimit { .. } => "device_limit",
        AllocError::AllocationFailed { .. } => "allocation_failed",
        // The same refusal as a record, ragged or triangle id that is
        // already a column: one code for an id already taken.
        AllocError::DuplicateId(_) => "duplicate_id",
        AllocError::EmptySource => "empty_column",
        AllocError::CounterExhausted { .. } => "counter_exhausted",
        AllocError::Internal { .. } => "internal",
        #[allow(unreachable_patterns)]
        _ => "pool_error",
    }
}

impl JsErrorSource for renderer::FiggyError {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        figgy_error_code(self)
    }

    /// A memory refusal carries its byte fields, as a registration error
    /// does ([`column_registration_error`]).
    fn into_js(self) -> JsValue {
        let code = figgy_error_code(&self);
        figgy_error_with_fields(self, &code)
    }
}

impl JsErrorSource for renderer::ConfigError {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        rule_code(&self.kind)
    }
}

impl JsErrorSource for renderer::RuleKind {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        rule_code(self)
    }
}

impl JsErrorSource for renderer::RadialError {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        match self {
            renderer::RadialError::Invalid(kind) => rule_code(kind),
            renderer::RadialError::Budget { .. } => "budget_exceeded".into(),
            renderer::RadialError::Gpu(_) => "gpu_validation".into(),
            _ => "radial_error".into(),
        }
    }
}

impl JsErrorSource for crate::DocumentError {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        match self {
            crate::DocumentError::Rule(kind) => rule_code(kind),
            crate::DocumentError::Json(_) => "json".into(),
            crate::DocumentError::Options(_) => "invalid_options".into(),
        }
    }
}

/// A legacy document refusal as a JS error (#334): options a document call
/// refuses throw `code` `"invalid_options"`, a rule refusal its rule's
/// code and a JSON error `"json"` ([`js_err`]).
pub(crate) fn document_error(error: crate::DocumentError) -> JsValue {
    js_err(error)
}

/// An `Error` with `code` and `message` and no other field: the error of a
/// check the web wrapper makes itself.
pub(crate) fn web_error<'a>(
    code: &'static str,
    message: impl Into<std::borrow::Cow<'a, str>>,
) -> JsValue {
    coded_error(&message.into(), code, [])
}

/// Implements [`JsErrorSource`] for an error type that has one code.
macro_rules! single_code {
    ($($ty:ty => $code:literal,)*) => {
        $(impl JsErrorSource for $ty {
            fn code(&self) -> std::borrow::Cow<'static, str> {
                $code.into()
            }
        })*
    };
}

single_code! {
    serde_json::Error => "json",
    std::collections::TryReserveError => "allocation_failed",
    std::num::TryFromIntError => "out_of_range",
    renderer::GpuPickError => "gpu_pick",
    renderer::GpuExtentError => "gpu_extent",
    wgpu::BufferAsyncError => "gpu_readback",
    wgpu::MapRangeError => "gpu_readback",
    futures_channel::oneshot::Canceled => "gpu_readback",
    wgpu::RequestDeviceError => "device_creation_failed",
    wgpu::RequestAdapterError => "adapter_unavailable",
    wgpu::CreateSurfaceError => "surface_creation_failed",
}

impl JsErrorSource for renderer::theme::ThemeError {
    fn code(&self) -> std::borrow::Cow<'static, str> {
        use renderer::theme::ThemeError;
        match self {
            ThemeError::UnknownName { .. } => "theme_unknown_name",
            ThemeError::WrongKind { .. } => "theme_wrong_kind",
            ThemeError::UnsupportedDrawStyle { .. } => "theme_draw_style",
            ThemeError::SubplotIndex(_) => "subplot_index",
            _ => "theme_error",
        }
        .into()
    }

    fn into_js(self) -> JsValue {
        theme_error(self)
    }
}

/// A refusal as a JS `Error` with a `code` (#295), built as
/// [`column_registration_error`] builds a registration error: `message` is
/// the sentence, `code` names the refusal, and `fields` ride along. A field
/// that cannot be attached still reports the refusal, as a message that
/// names the missing field.
pub(crate) fn coded_error<'a>(
    message: &str,
    code: &str,
    fields: impl IntoIterator<Item = (&'a str, JsValue)>,
) -> JsValue {
    let js_error = js_sys::Error::new(message);
    let object: &JsValue = js_error.as_ref();
    let attached = std::iter::once(("code", JsValue::from_str(code)))
        .chain(fields)
        .try_for_each(|(key, value)| {
            match js_sys::Reflect::set(object, &JsValue::from_str(key), &value) {
                Ok(true) => Ok(()),
                Ok(false) | Err(_) => Err(unattached(message, key)),
            }
        });
    match attached {
        Ok(()) => js_error.into(),
        Err(plain) => plain,
    }
}

/// The `Error` thrown when a field cannot be attached to an error object:
/// the message names the field. Setting a property on a fresh `Error` does
/// not fail, so this is a guard, not a path a host meets.
fn unattached(message: &str, key: &str) -> JsValue {
    js_sys::Error::new(&format!(
        "{message} (the `{key}` field could not be attached to the error object)"
    ))
    .into()
}

/// `object`, an `Error` a staged call rethrows with a longer message, with
/// `fields` set on it and a `code`: the cause's own `code` (a rule or
/// registration refusal keeps its code and byte fields) or `fallback` when
/// the cause had none. A field that cannot be set leaves the error as it
/// is; its message names the stage either way.
pub(crate) fn with_stage_fields<'a>(
    object: js_sys::Error,
    fallback: &str,
    fields: impl IntoIterator<Item = (&'a str, JsValue)>,
) -> JsValue {
    let target: &JsValue = object.as_ref();
    let has_code = js_sys::Reflect::get(target, &JsValue::from_str("code"))
        .ok()
        .is_some_and(|code| code.is_string());
    let code = (!has_code).then(|| ("code", JsValue::from_str(fallback)));
    for (key, value) in code.into_iter().chain(fields) {
        if !matches!(
            js_sys::Reflect::set(target, &JsValue::from_str(key), &value),
            Ok(true)
        ) {
            break;
        }
    }
    object.into()
}

/// `names` as a JS array of strings.
pub(crate) fn js_names(names: &[&str]) -> js_sys::Array {
    names
        .iter()
        .map(|name| JsValue::from_str(name))
        .collect::<js_sys::Array>()
}

/// A theme or subplot refusal (#295) as a coded JS `Error`
/// ([`coded_error`]):
///
/// | `code` | Refusal | Fields |
/// |---|---|---|
/// | `theme_unknown_name` | `ThemeError::UnknownName` | `names` |
/// | `theme_wrong_kind` | `ThemeError::WrongKind` | |
/// | `theme_draw_style` | `ThemeError::UnsupportedDrawStyle` | `series_id` |
/// | `subplot_index` | `ThemeError::SubplotIndex` | `index`, `count` |
pub(crate) fn theme_error(error: renderer::theme::ThemeError) -> JsValue {
    use renderer::theme::ThemeError;
    match &error {
        ThemeError::UnknownName { names, .. } => coded_error(
            &error.to_string(),
            "theme_unknown_name",
            [("names", js_names(names).into())],
        ),
        ThemeError::WrongKind { .. } => coded_error(&error.to_string(), "theme_wrong_kind", []),
        ThemeError::UnsupportedDrawStyle { series_id } => coded_error(
            &error.to_string(),
            "theme_draw_style",
            [("series_id", JsValue::from_str(series_id))],
        ),
        ThemeError::SubplotIndex(index) => subplot_index_error(*index),
        _ => coded_error(&error.to_string(), "theme_error", []),
    }
}

/// An index past the chart's subplots: `code` `"subplot_index"`, with the
/// `index` asked for and the subplot `count`.
pub(crate) fn subplot_index_error(error: renderer::theme::SubplotIndexError) -> JsValue {
    coded_error(
        &error.to_string(),
        "subplot_index",
        [
            ("index", JsValue::from(error.index as f64)),
            ("count", JsValue::from(error.count as f64)),
        ],
    )
}

/// `index` checked against `count` subplots, as a coded error.
pub(crate) fn check_subplot(index: usize, count: usize) -> Result<(), JsValue> {
    renderer::theme::SubplotIndexError::check(index, count).map_err(subplot_index_error)
}

/// `theme` as a plain JS object: its fields, colours as `{r, g, b, a}`.
pub(crate) fn theme_to_js(theme: &renderer::theme::Theme) -> Result<JsValue, JsValue> {
    to_js(theme)
}

/// A theme object a host edited (`FiggyChart::theme`), read back; an object
/// that is not a theme throws an `Error` with `code` `"theme_invalid"`.
pub(crate) fn theme_from_js(value: &JsValue) -> Result<renderer::theme::Theme, JsValue> {
    let invalid = |reason: String| {
        coded_error(
            &format!("not a theme object: {reason}; pass an object `theme(name)` handed out"),
            "theme_invalid",
            [],
        )
    };
    let json = js_sys::JSON::stringify(value)
        .map_err(|_| invalid("it does not serialize to JSON".into()))?;
    let json = json
        .as_string()
        .ok_or_else(|| invalid("it does not serialize to a JSON string".into()))?;
    crate::read_strict(&json, "theme").map_err(invalid)
}

/// The JSON text of `value`, an object (or array, number, boolean or
/// `null`) a host passes where a method takes a document value (#499):
/// `JSON.stringify` of it. A string is refused with `code`
/// `"invalid_argument"`, since the API takes objects, not JSON text; the
/// document text forms (`setConfigJson`, `setSeriesJson`) take text.
/// `undefined`, a function or a value `JSON.stringify` refuses (a cycle, a
/// `BigInt`) throws `code` `"json"`.
pub(crate) fn json_text(value: &JsValue, what: &str) -> Result<String, JsValue> {
    if value.is_string() {
        return Err(web_error(
            "invalid_argument",
            format!("`{what}` must be an object, not JSON text: pass the parsed value"),
        ));
    }
    js_sys::JSON::stringify(value)
        .ok()
        .and_then(|text| text.as_string())
        .ok_or_else(|| web_error("json", format!("`{what}` does not serialize to JSON")))
}

/// [`json_text`] for a value that may itself be a string: a layer
/// (`"Base"`, `"Annotations"`) is written as a string in the document, so
/// it is read as a value, not refused as JSON text.
pub(crate) fn value_text(value: &JsValue, what: &str) -> Result<String, JsValue> {
    if value.is_string() {
        return js_sys::JSON::stringify(value)
            .ok()
            .and_then(|text| text.as_string())
            .ok_or_else(|| web_error("json", format!("`{what}` does not serialize to JSON")));
    }
    json_text(value, what)
}

/// `value`, an argument object a host passed ([`json_text`]), read as `T`
/// like [`from_js`], except that a top-level field `T` does not have throws too
/// (`code` `"json"`, naming every such field) instead of being
/// dropped: a misspelt optional field, or an object of another shape whose
/// fields all have defaults, would otherwise read silently as defaults.
/// For setter arguments only; documents keep [`from_js`], which ignores
/// unknown fields, so saved documents read as before.
pub(crate) fn from_js_strict<T: serde::de::DeserializeOwned>(
    value: &JsValue,
    what: &str,
) -> Result<T, JsValue> {
    crate::read_strict(&json_text(value, what)?, what).map_err(|error| web_error("json", error))
}

/// `value`, a document value a host passed ([`json_text`]), read as `T`.
/// A value that is not a `T` throws `code` `"json"` with serde's message.
pub(crate) fn from_js<T: serde::de::DeserializeOwned>(
    value: &JsValue,
    what: &str,
) -> Result<T, JsValue> {
    serde_json::from_str(&json_text(value, what)?).map_err(js_err)
}

/// The JS value of the JSON text `text` (`JSON.parse`): how every method
/// returns a document value as an object (#499).
pub(crate) fn parse_text(text: &str) -> Result<JsValue, JsValue> {
    js_sys::JSON::parse(text).map_err(|_| web_error("json", "the result is not valid JSON"))
}

/// `value` as the JS object of its JSON ([`parse_text`]).
pub(crate) fn to_js<T: serde::Serialize + ?Sized>(value: &T) -> Result<JsValue, JsValue> {
    parse_text(&serde_json::to_string(value).map_err(js_err)?)
}

/// `e` as the `Error` the JS API throws ([`JsErrorSource`]).
pub(crate) fn js_err(e: impl JsErrorSource) -> JsValue {
    e.into_js()
}

/// A column registration refusal (#295): `code` names the memory refusal
/// (`pool_space`, `budget_exceeded`, `device_limit`, `allocation_failed`)
/// or is `registration_failed`, with the byte fields of
/// [`figgy_error_with_fields`].
pub(super) fn column_registration_error(error: renderer::FiggyError) -> JsValue {
    let code = figgy_error_code(&error);
    let code = match code.as_ref() {
        "pool_space" | "budget_exceeded" | "device_limit" | "allocation_failed" => code,
        _ => "registration_failed".into(),
    };
    figgy_error_with_fields(error, &code)
}

/// `error` as an `Error` with `code` and, for a memory refusal, the byte
/// fields `requested_bytes`, `limit_bytes`, `largest_free_bytes` and
/// `total_free_bytes` that apply (a count past 2^53 - 1 is a decimal
/// string); a missing face (`no_font`) carries the font `role` it names
/// (`"sans"`, `"math"` or `"handwritten"`).
pub(super) fn figgy_error_with_fields(error: renderer::FiggyError, code: &str) -> JsValue {
    let (requested, limit, largest_free, total_free) = match &error {
        renderer::FiggyError::Pool(AllocError::OutOfSpace {
            requested,
            largest_free,
            total_free,
        }) => (
            Some(*requested),
            None,
            Some(*largest_free),
            Some(*total_free),
        ),
        renderer::FiggyError::Pool(
            AllocError::BudgetExceeded {
                requested, limit, ..
            }
            | AllocError::ResourceLimit {
                requested, limit, ..
            },
        )
        | renderer::FiggyError::GpuResourceLimit {
            requested, limit, ..
        } => (Some(*requested), Some(*limit), None, None),
        _ => (None, None, None, None),
    };
    let bytes = |value: Option<u64>| {
        value.map(|value| {
            if value <= 9_007_199_254_740_991 {
                JsValue::from_f64(value as f64)
            } else {
                JsValue::from_str(&value.to_string())
            }
        })
    };
    let role = match &error {
        renderer::FiggyError::NoFont { role } => Some(JsValue::from_str(&role.to_string())),
        _ => None,
    };
    let fields = [
        ("requested_bytes", bytes(requested)),
        ("limit_bytes", bytes(limit)),
        ("largest_free_bytes", bytes(largest_free)),
        ("total_free_bytes", bytes(total_free)),
        ("role", role),
    ];
    coded_error(
        &error.to_string(),
        code,
        fields
            .into_iter()
            .filter_map(|(key, value)| value.map(|value| (key, value))),
    )
}

pub(super) fn js_safe_u64(value: f64, name: &str) -> Result<u64, JsValue> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value > 9_007_199_254_740_991.0
    {
        return Err(web_error(
            "invalid_argument",
            format!("{name} must be a non-negative safe integer"),
        ));
    }
    Ok(value as u64)
}

/// Series color rotations (mirror of `model::ColorCycle`), passed as a
/// string (#499): `"Classic"`, `"Vivid"`, `"Balanced"`, ... `Balanced` is
/// the default cycle a new series takes. The categorical presets from
/// public palettes (#357) are `Balanced` (D3 category10 / matplotlib
/// tab10), `ColorblindSafe` (Okabe–Ito), `Tableau10`, `Set2` and `Dark2`
/// (ColorBrewer, Apache-2.0), `Plotly` and `HighContrast` (plotly.py
/// Dark24); `crates/renderer/USAGE.md` ("Palette presets") lists each source and
/// licence. Any other string throws `code` `"invalid_argument"`.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorCycle {
    Classic = "Classic",
    Vivid = "Vivid",
    Balanced = "Balanced",
    ColorblindSafe = "ColorblindSafe",
    Monochrome = "Monochrome",
    Tableau10 = "Tableau10",
    Set2 = "Set2",
    Dark2 = "Dark2",
    Plotly = "Plotly",
    HighContrast = "HighContrast",
}

impl ColorCycle {
    /// The renderer's cycle; a string that names none throws.
    pub(crate) fn resolve(self) -> Result<renderer::ColorCycle, JsValue> {
        Ok(match self {
            ColorCycle::Classic => renderer::ColorCycle::Classic,
            ColorCycle::Vivid => renderer::ColorCycle::Vivid,
            ColorCycle::Balanced => renderer::ColorCycle::Balanced,
            ColorCycle::ColorblindSafe => renderer::ColorCycle::ColorblindSafe,
            ColorCycle::Monochrome => renderer::ColorCycle::Monochrome,
            ColorCycle::Tableau10 => renderer::ColorCycle::Tableau10,
            ColorCycle::Set2 => renderer::ColorCycle::Set2,
            ColorCycle::Dark2 => renderer::ColorCycle::Dark2,
            ColorCycle::Plotly => renderer::ColorCycle::Plotly,
            ColorCycle::HighContrast => renderer::ColorCycle::HighContrast,
            _ => return Err(web_error("invalid_argument", "unknown color cycle")),
        })
    }
}

/// CSS color strings (`"rgb(r g b / a)"`) for a cycle — lets the host UI
/// render swatches / legends with exactly the chart's palette.
///
/// JS: `colorCycleCss("Balanced")`
#[wasm_bindgen(js_name = colorCycleCss)]
pub fn color_cycle_css(cycle: ColorCycle) -> Result<Vec<String>, JsValue> {
    Ok(cycle
        .resolve()?
        .colors()
        .iter()
        .map(|c| {
            format!(
                "rgb({} {} {} / {})",
                (c.r * 255.0).round() as u8,
                (c.g * 255.0).round() as u8,
                (c.b * 255.0).round() as u8,
                c.a,
            )
        })
        .collect())
}

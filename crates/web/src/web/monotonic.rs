//! Monotonic-x line series (#271) in the browser: the four calls that
//! take a group's source (`setMonotonic`, `appendMonotonic`,
//! `resizeMonotonic` and `fitLayout`), `needsSource`,
//! `monotonicGroups` and the exports that take the groups' sources.
//!
//! A host passes a group's samples as typed arrays of one of the six
//! element types (`Float64Array`, `Float32Array`, `Int32Array`,
//! `Int16Array`, `Uint16Array`, `Uint8Array`): an `Array` of them, one per
//! channel, or one interleaved, sample-major array with a `stride` (and the
//! frame columns its channels draw, every column by default). The arrays
//! are borrowed for the call: the renderer asks for the samples it reads
//! (the visible slice and one on each side, or the new samples), and only
//! those are copied into wasm memory, a bounded chunk at a time. Nothing is
//! kept after the call (M1, M3).

use super::*;
use renderer::MonotonicGroupRef;
use renderer::MonotonicRange;
use renderer::monotonic::{MonotonicElement, MonotonicRun, MonotonicSource};
use renderer::{MonotonicAppend, MonotonicSourceRef, MonotonicUpdate};
use wasm_bindgen::JsCast;

/// Samples per channel copied from the host's arrays into wasm memory per
/// step of a lend: the transfer chunk, not a limit on the samples a call
/// takes (rule 10).
const CHUNK: usize = 1 << 15;

/// A typed array element type and its JavaScript array.
trait JsElement: MonotonicElement + Default {
    type Array: JsCast + Clone;
    fn length(array: &Self::Array) -> u32;
    /// Copies `array[begin..end]` into `dst` (of that length).
    fn copy(array: &Self::Array, begin: u32, end: u32, dst: &mut [Self]);
}

macro_rules! js_element {
    ($($t:ty => $array:ty),*) => {$(
        impl JsElement for $t {
            type Array = $array;
            fn length(array: &$array) -> u32 {
                array.length()
            }
            fn copy(array: &$array, begin: u32, end: u32, dst: &mut [$t]) {
                array.subarray(begin, end).copy_to(dst);
            }
        }
    )*};
}

js_element!(
    f64 => js_sys::Float64Array,
    f32 => js_sys::Float32Array,
    i32 => js_sys::Int32Array,
    i16 => js_sys::Int16Array,
    u16 => js_sys::Uint16Array,
    u8 => js_sys::Uint8Array
);

/// How the host's arrays hold the channels.
enum Layout<A> {
    /// One array per channel.
    Channels(Vec<A>),
    /// One sample-major array: frame `i` is `values[i * stride ..]`, and
    /// channel `n` reads column `columns[n]`.
    Interleaved {
        values: A,
        stride: usize,
        columns: Vec<usize>,
    },
}

/// A browser host's samples for one call, read from its typed arrays,
/// with their grid.
struct JsSource<T: JsElement> {
    start: f64,
    interval: f64,
    layout: Layout<T::Array>,
    len: usize,
    truncated: bool,
    /// The transfer chunk a lend copies into, allocated with the source so
    /// that a chunk which cannot be allocated refuses the call that lends
    /// instead of lending nothing (M2, M7). Its size is bounded by `CHUNK`
    /// and the channels (or the frame), never by the data length.
    chunk: std::cell::Cell<Vec<T>>,
}

/// The transfer chunk of `values` values, filled with zeros.
fn chunk_buffer<T: JsElement>(values: usize) -> Result<Vec<T>, JsValue> {
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(values).map_err(|_| {
        layout_error(&format!(
            "the transfer chunk of {values} values cannot be allocated"
        ))
    })?;
    buffer.resize(values, T::default());
    Ok(buffer)
}

fn layout_error(reason: &str) -> JsValue {
    web_error("invalid_argument", format!("monotonic data: {reason}"))
}

impl<T: JsElement> JsSource<T> {
    /// `data`, at `start + i × interval`, as a source of element type `T`;
    /// `None` when its arrays hold another type.
    fn new(
        (start, interval): (f64, f64),
        data: &JsValue,
        stride: Option<u32>,
        columns: Option<&[u32]>,
    ) -> Result<Option<Self>, JsValue> {
        if let Some(values) = data.dyn_ref::<T::Array>() {
            let stride = stride
                .filter(|&stride| stride > 0)
                .ok_or_else(|| layout_error("an interleaved array needs a positive stride"))?
                as usize;
            let columns: Vec<usize> = match columns {
                Some(columns) => columns.iter().map(|&c| c as usize).collect(),
                None => (0..stride).collect(),
            };
            if let Some(&column) = columns.iter().find(|&&c| c >= stride) {
                return Err(layout_error(&format!(
                    "column {column} lies outside a frame of {stride} values"
                )));
            }
            let len = T::length(values) as usize / stride;
            let chunk = chunk_buffer(CHUNK.min(len) * stride)?;
            return Ok(Some(Self {
                start,
                interval,
                layout: Layout::Interleaved {
                    values: values.clone(),
                    stride,
                    columns,
                },
                len,
                truncated: false,
                chunk: std::cell::Cell::new(chunk),
            }));
        }
        let Some(list) = data.dyn_ref::<js_sys::Array>() else {
            return Ok(None);
        };
        let first = list.get(0);
        if !first.is_instance_of::<T::Array>() {
            return Ok(None);
        }
        if stride.is_some() || columns.is_some() {
            return Err(layout_error(
                "an array of channels takes no stride or columns",
            ));
        }
        let mut arrays = Vec::new();
        arrays
            .try_reserve_exact(list.length() as usize)
            .map_err(|_| layout_error("the channel list could not be allocated"))?;
        for item in list.iter() {
            let array = item
                .dyn_into::<T::Array>()
                .map_err(|_| layout_error("every channel is a typed array of one element type"))?;
            arrays.push(array);
        }
        let lengths = || arrays.iter().map(|a| T::length(a) as usize);
        let len = lengths().min().unwrap_or(0);
        let truncated = lengths().any(|l| l != len);
        let chunk = chunk_buffer(CHUNK.min(len) * arrays.len())?;
        Ok(Some(Self {
            start,
            interval,
            layout: Layout::Channels(arrays),
            len,
            truncated,
            chunk: std::cell::Cell::new(chunk),
        }))
    }
}

impl<T: JsElement> MonotonicSource for JsSource<T> {
    type Element = T;

    fn start(&self) -> f64 {
        self.start
    }

    fn interval(&self) -> f64 {
        self.interval
    }

    fn len(&self) -> usize {
        self.len
    }

    fn channel_count(&self) -> usize {
        match &self.layout {
            Layout::Channels(arrays) => arrays.len(),
            Layout::Interleaved { columns, .. } => columns.len(),
        }
    }

    fn truncated(&self) -> bool {
        self.truncated
    }

    fn lend(&self, range: std::ops::Range<usize>, visit: &mut dyn FnMut(MonotonicRun<'_, T>)) {
        let end = range.end.min(self.len);
        let mut at = range.start;
        if at >= end {
            return;
        }
        let index = |i: usize| u32::try_from(i).ok();
        // The chunk allocated with the source; it goes back when the lend
        // ends (a lend inside a lend finds it empty and lends nothing, which
        // the renderer never does).
        let mut buffer = self.chunk.take();
        match &self.layout {
            Layout::Channels(arrays) => {
                // One chunk per channel, `CHUNK.min(len)` values each.
                let width = CHUNK.min(self.len);
                while buffer.len() >= width * arrays.len() && at < end {
                    let n = width.min(end - at);
                    let (Some(from), Some(to)) = (index(at), index(at + n)) else {
                        break;
                    };
                    for (c, array) in arrays.iter().enumerate() {
                        T::copy(array, from, to, &mut buffer[c * width..c * width + n]);
                    }
                    let slices: Vec<&[T]> = (0..arrays.len())
                        .map(|c| &buffer[c * width..c * width + n])
                        .collect();
                    if let Some(run) = MonotonicRun::slices(at, n, &slices, 0) {
                        visit(run);
                    }
                    at += n;
                }
            }
            Layout::Interleaved {
                values,
                stride,
                columns,
            } => {
                let frames = CHUNK.min(self.len);
                while buffer.len() >= frames * stride && at < end {
                    let n = frames.min(end - at);
                    let (Some(from), Some(to)) = (index(at * stride), index((at + n) * stride))
                    else {
                        break;
                    };
                    let chunk = &mut buffer[..n * stride];
                    T::copy(values, from, to, chunk);
                    if let Some(run) = MonotonicRun::interleaved(at, n, chunk, *stride, columns, 0)
                    {
                        visit(run);
                    }
                    at += n;
                }
            }
        }
        self.chunk.set(buffer);
    }
}

/// A source of any element type, owned for one call.
enum AnySource {
    F64(JsSource<f64>),
    F32(JsSource<f32>),
    I32(JsSource<i32>),
    I16(JsSource<i16>),
    U16(JsSource<u16>),
    U8(JsSource<u8>),
}

impl AnySource {
    /// `data`, at `start + i × interval` (`grid`), as a source of
    /// whichever element type its arrays hold.
    fn new(
        grid: (f64, f64),
        data: &JsValue,
        stride: Option<u32>,
        columns: Option<&[u32]>,
    ) -> Result<Self, JsValue> {
        macro_rules! try_type {
            ($t:ty, $variant:ident) => {
                if let Some(source) = JsSource::<$t>::new(grid, data, stride, columns)? {
                    return Ok(Self::$variant(source));
                }
            };
        }
        try_type!(f64, F64);
        try_type!(f32, F32);
        try_type!(i32, I32);
        try_type!(i16, I16);
        try_type!(u16, U16);
        try_type!(u8, U8);
        Err(layout_error(
            "pass a Float64Array, Float32Array, Int32Array, Int16Array, Uint16Array or \
             Uint8Array with a stride, or an array of them, one per channel",
        ))
    }

    fn as_ref(&self) -> MonotonicSourceRef<'_> {
        match self {
            Self::F64(s) => MonotonicSourceRef::new(s),
            Self::F32(s) => MonotonicSourceRef::new(s),
            Self::I32(s) => MonotonicSourceRef::new(s),
            Self::I16(s) => MonotonicSourceRef::new(s),
            Self::U16(s) => MonotonicSourceRef::new(s),
            Self::U8(s) => MonotonicSourceRef::new(s),
        }
    }
}

/// Runs `$call` with `$source` bound to the typed source in `$any`.
macro_rules! with_source {
    ($any:expr, $source:ident => $call:expr) => {
        match &$any {
            AnySource::F64($source) => $call,
            AnySource::F32($source) => $call,
            AnySource::I32($source) => $call,
            AnySource::I16($source) => $call,
            AnySource::U16($source) => $call,
            AnySource::U8($source) => $call,
        }
    };
}

fn update_json(update: &MonotonicUpdate) -> Result<JsValue, JsValue> {
    to_js(&serde_json::json!({
        "len": update.len,
        "truncated": update.truncated,
        "dropped": update.dropped,
        "x_range": [update.x_range.0, update.x_range.1],
        "pixel_offset": update.pixel_offset,
    }))
}

/// One group of the `sources` a call takes: `{ group, start, interval,
/// data, stride?, columns? }`.
struct LentGroup {
    group: String,
    source: AnySource,
}

fn field(object: &JsValue, name: &str) -> Result<JsValue, JsValue> {
    js_sys::Reflect::get(object, &JsValue::from_str(name))
}

/// `entry`, `{ start, interval, data, stride?, columns? }`, as group
/// `group`'s source.
fn source_group(entry: &JsValue, group: String) -> Result<LentGroup, JsValue> {
    let number = |name: &str| -> Result<f64, JsValue> {
        field(entry, name)?
            .as_f64()
            .ok_or_else(|| layout_error(&format!("a monotonic source needs a numeric {name}")))
    };
    let (stride, columns) = source_layout(entry)?;
    let grid = (number("start")?, number("interval")?);
    let source = AnySource::new(grid, &field(entry, "data")?, stride, columns.as_deref())?;
    Ok(LentGroup { group, source })
}

/// The `stride` and `columns` of a source or samples object: an
/// interleaved layout's frame stride and the frame columns it reads.
fn source_layout(entry: &JsValue) -> Result<(Option<u32>, Option<Vec<u32>>), JsValue> {
    let stride = field(entry, "stride")?.as_f64().map(|s| s as u32);
    let columns_value = field(entry, "columns")?;
    let columns: Option<Vec<u32>> = if columns_value.is_undefined() || columns_value.is_null() {
        None
    } else {
        // An array or a typed array of frame columns; anything else (a
        // number would read as that many zeros) is refused.
        if !js_sys::Array::is_array(&columns_value) && !js_sys::ArrayBuffer::is_view(&columns_value)
        {
            return Err(layout_error("columns is an array of frame column indices"));
        }
        Some(js_sys::Uint32Array::new(&columns_value).to_vec())
    };
    Ok((stride, columns))
}

/// One source object, `{ group, start, interval, data, stride?,
/// columns? }`, as its group's source.
fn lent_group(entry: &JsValue) -> Result<LentGroup, JsValue> {
    if !entry.is_object() {
        return Err(layout_error(
            "a monotonic source is { group, start, interval, data, stride?, columns? }",
        ));
    }
    let group = field(entry, "group")?
        .as_string()
        .ok_or_else(|| layout_error("a monotonic source names its group"))?;
    source_group(entry, group)
}

/// `appendMonotonic`'s options, `{ sliding? }` or `undefined`, as
/// `sliding`.
fn append_options(options: &JsValue) -> Result<bool, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(false);
    }
    let sliding = field(options, "sliding")?;
    if sliding.is_undefined() {
        return Ok(false);
    }
    sliding
        .as_bool()
        .ok_or_else(|| layout_error("options.sliding is a boolean"))
}

/// The groups of a call's `sources`, an array of `{ group, start,
/// interval, data, stride?, columns? }`.
fn lent_groups(sources: &js_sys::Array) -> Result<Vec<LentGroup>, JsValue> {
    let mut groups = Vec::new();
    groups
        .try_reserve_exact(sources.length() as usize)
        .map_err(|_| layout_error("the monotonic sources could not be allocated"))?;
    for entry in sources.iter() {
        groups.push(lent_group(&entry)?);
    }
    Ok(groups)
}

/// `value`, `{ x, y, width, height }` in document pixels, as a plot rect;
/// `undefined` or `null` for none.
fn plot_rect(value: &JsValue) -> Result<Option<renderer::layout::Rect>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let number = |name: &str| -> Result<u32, JsValue> {
        field(value, name)?
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0 && *v <= f64::from(u32::MAX))
            .map(|v| v as u32)
            .ok_or_else(|| layout_error(&format!("a plot rect needs a non-negative {name}")))
    };
    Ok(Some(renderer::layout::Rect {
        x: number("x")?,
        y: number("y")?,
        width: number("width")?,
        height: number("height")?,
    }))
}

/// `range`, `[min, max]` or `"autoscale"`, as the range `setMonotonic`
/// sets.
fn monotonic_range(range: &JsValue) -> Result<MonotonicRange, JsValue> {
    if range.as_string().as_deref() == Some("autoscale") {
        return Ok(MonotonicRange::Autoscale);
    }
    let pair = range
        .dyn_ref::<js_sys::Array>()
        .filter(|pair| pair.length() == 2)
        .and_then(|pair| Some((pair.get(0).as_f64()?, pair.get(1).as_f64()?)));
    match pair {
        Some((min, max)) => Ok(MonotonicRange::X { min, max }),
        None => Err(layout_error("the range is [x_min, x_max] or \"autoscale\"")),
    }
}

impl FiggyChart {
    /// Whether the kernel shows a monotonic chart (#271).
    pub(super) fn has_monotonic(&self) -> Result<bool, JsValue> {
        Ok(self.monotonic.is_some())
    }

    /// The monotonic chart the kernel shows; refused when it shows a
    /// general one (`setMonotonicDocument` first).
    pub(super) fn monotonic_id(&self) -> Result<renderer::MonotonicChartId, JsValue> {
        self.monotonic.ok_or_else(|| {
            web_error(
                "monotonic_chart",
                "monotonic calls need a monotonic chart: call set_monotonic_document first",
            )
        })
    }

    /// The calls of the monotonic chart the kernel shows.
    fn monotonic_chart(&mut self) -> Result<renderer::MonotonicChart<'_>, JsValue> {
        let id = self.monotonic_id()?;
        self.renderer.monotonic_chart(id).map_err(js_err)
    }

    /// Refuses a streamed call while the kernel shows a monotonic chart: a
    /// monotonic series is fed by its own calls, never streamed (M5).
    pub(super) fn refuse_streaming(&self) -> Result<(), JsValue> {
        match self.monotonic {
            Some(_) => Err(web_error(
                "monotonic_chart",
                "a monotonic chart is not streamed: its series are fed by set_monotonic",
            )),
            None => Ok(()),
        }
    }
}

#[wasm_bindgen]
impl FiggyChart {
    /// The full call of a monotonic group (#271). `source` is one entry of
    /// the `sources` `resizeMonotonic` takes (#499):
    /// `{ group, start, interval, data, stride?, columns? }`. Every series
    /// of the chart that names `group` is reduced in full from `data`, its
    /// samples at `x = start + i × interval`. `data` is an `Array` of typed
    /// arrays, one per channel (leave `stride` and `columns` undefined), or
    /// one interleaved typed array with `stride` values per frame, its
    /// channels the frame `columns` (every column by default). Any of
    /// `Float64Array`, `Float32Array`, `Int32Array`, `Int16Array`,
    /// `Uint16Array` and `Uint8Array`. `range` sets the x range of the
    /// group's axes, the only call that does: `[x_min, x_max]`, or
    /// `"autoscale"` to fit the x range to the samples' span and each y axis
    /// the group draws on to the values every monotonic series on that axis
    /// keeps, this group's and any other's (the general auto-fit refuses the
    /// chart). Returns `{ len, truncated, dropped, x_range, pixel_offset }`.
    /// JS: `chart.setMonotonic({ group: "daq", start: 0, interval: 1e-3, data: [ch0, ch1] }, "autoscale")`
    #[wasm_bindgen(js_name = setMonotonic, unchecked_return_type = "FiggyMonotonicUpdate")]
    pub fn set_monotonic(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource")] source: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicRange")] range: JsValue,
    ) -> Result<JsValue, JsValue> {
        let range = monotonic_range(&range)?;
        let LentGroup { group, source } = lent_group(&source)?;
        let mut chart = self.monotonic_chart()?;
        let update =
            with_source!(source, s => chart.set_monotonic(&group, s, range)).map_err(js_err)?;
        self.sync_hitmap()?;
        update_json(&update)
    }

    /// The append call of a monotonic group (#271). `samples` is
    /// `{ group, data, stride?, columns? }` (#499): `data` holds only the
    /// new samples of every channel, in either layout of `setMonotonic`;
    /// the samples continue the grid of the full call, so they carry no
    /// `start` or `interval`. `options` is `{ sliding? }`: with `sliding`,
    /// the window keeps its length and the chart's x range moves by
    /// exactly the new samples' span; the host may drop every sample
    /// before the window. Returns the update.
    /// JS: `chart.appendMonotonic({ group: "daq", data: [new0, new1] }, { sliding: true })`
    #[wasm_bindgen(js_name = appendMonotonic, unchecked_return_type = "FiggyMonotonicUpdate")]
    pub fn append_monotonic(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSamples")] samples: JsValue,
        #[wasm_bindgen(unchecked_param_type = "FiggyAppendOptions")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let sliding = append_options(&options)?;
        let group = field(&samples, "group")?
            .as_string()
            .ok_or_else(|| layout_error("the samples name their group"))?;
        if !field(&samples, "start")?.is_undefined() || !field(&samples, "interval")?.is_undefined()
        {
            return Err(layout_error(
                "appended samples continue the grid of setMonotonic: they take no start or interval",
            ));
        }
        let (stride, columns) = source_layout(&samples)?;
        // The new samples continue the grid of the full call: an append
        // reads neither the source's start nor its interval.
        let source = AnySource::new(
            (f64::NAN, f64::NAN),
            &field(&samples, "data")?,
            stride,
            columns.as_deref(),
        )?;
        let mut chart = self.monotonic_chart()?;
        let options = MonotonicAppend::new(sliding);
        let update = with_source!(source, s => chart.append_monotonic(&group, s, options))
            .map_err(js_err)?;
        if sliding {
            // The slide moved the x range in the document.
            self.sync_hitmap()?;
        }
        update_json(&update)
    }

    /// Shows a monotonic chart (#271): `config` and `series`, a
    /// document and series as `setConfig` and `setSeries` take them,
    /// registered as a monotonic chart, which alone may hold monotonic line
    /// series. Its x range and plot are written only by `setMonotonic`,
    /// `appendMonotonic`, `resizeMonotonic` and `fitLayout`; every other
    /// setter edits its document as on any chart and refuses a document
    /// that would move them. Its monotonic series draw nothing until their
    /// group's first `setMonotonic`. A previous monotonic chart is
    /// replaced; `clearMonotonicDocument` shows the general chart again.
    /// The document keeps the general chart's `chart_area`: the surface owns
    /// it, and `resizeMonotonic` alone changes it. A Feynman series is
    /// refused (`MonotonicFeynman`), here and by `setSeries` while the
    /// chart is shown. Streamed calls and `loadDemo` refuse the chart
    /// while it is shown (#468).
    #[wasm_bindgen(js_name = setMonotonicDocument)]
    pub fn set_monotonic_document(
        &mut self,
        #[wasm_bindgen(js_name = config, unchecked_param_type = "FiggyConfig")]
        config_json: JsValue,
        #[wasm_bindgen(js_name = series, unchecked_param_type = "FiggySeriesConfig[]")] series_json: JsValue,
    ) -> Result<(), JsValue> {
        let mut config: renderer::Config = from_js(&config_json, "config_json")?;
        let series: Vec<SeriesConfig> = from_js(&series_json, "series_json")?;
        config.chart_area = self
            .renderer
            .chart(self.chart_id)
            .map(|chart| chart.config())
            .map_err(js_err)?
            .chart_area
            .clone();
        crate::web::fill_annotation_ids(&mut config.annotations.items);
        let id = self
            .renderer
            .register_monotonic_chart(config, series)
            .map_err(js_err)?;
        let area = self
            .renderer
            .monotonic_chart_ref(id)
            .map(|chart| chart.config())
            .map_err(js_err)?
            .chart_area
            .0;
        let shown = self
            .renderer
            .monotonic_chart(id)
            .and_then(|mut chart| chart.resize(area, None, Some(self.surface_size), &[]));
        if let Err(error) = shown {
            self.renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        if let Some(previous) = self.monotonic.replace(id) {
            self.renderer
                .monotonic_chart(previous)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
        }
        self.set_selected_annotation(None);
        self.sync_hitmap()?;
        self.view_dirty = true;
        Ok(())
    }

    /// Removes the monotonic chart and shows the general one again (#271).
    #[wasm_bindgen(js_name = clearMonotonicDocument)]
    pub fn clear_monotonic_document(&mut self) -> Result<(), JsValue> {
        if let Some(id) = self.monotonic.take() {
            self.renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
            // A resize made while the monotonic chart was shown moved only
            // that chart: the general one is placed on the surface again.
            self.renderer
                .chart_mut(self.chart_id)
                .and_then(|mut chart| chart.set_display(Some(self.surface_size)))
                .map_err(js_err)?;
            self.set_selected_annotation(None);
            self.sync_hitmap()?;
            self.view_dirty = true;
        }
        Ok(())
    }

    /// Resizes the canvas surface to `width` × `height` device pixels on a
    /// chart with monotonic series (#271), and the plot to `plot_area`
    /// (`{ x, y, width, height }` in document pixels, as
    /// `takePlotResizeRequest` proposes it; `undefined` keeps the
    /// margins): the resize call that takes the groups' sources,
    /// `[{ group, start, interval, data, stride?, columns? }]`, `data` as
    /// `setMonotonic` takes it. Each group whose series the resize maps to
    /// other device pixels is reduced again in this call. Atomic: without a
    /// source a moved group needs, the call is refused with
    /// `MonotonicSourceRequired` and changes nothing; `resize` refuses such
    /// a chart the same way.
    #[wasm_bindgen(js_name = resizeMonotonic)]
    pub fn resize_monotonic(
        &mut self,
        width: u32,
        height: u32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
        #[wasm_bindgen(js_name = plotArea, unchecked_param_type = "FiggyRect | undefined")]
        plot_area: JsValue,
    ) -> Result<(), JsValue> {
        let (w, h) = (width.max(1), height.max(1));
        let plot_area = plot_rect(&plot_area)?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        self.check_surface_size(w, h)?;
        let area = self.chart_config()?.chart_area.0;
        let previous_plot = match plot_area {
            Some(_) => self.chart_config()?.data_area().ok().map(|area| area.0),
            None => None,
        };
        self.monotonic_chart()?
            .resize(area, plot_area, Some((w, h)), &refs)
            .map_err(js_err)?;
        if let Err(error) = self.renderer.resize(w, h) {
            // Atomic: the chart goes back to the surface it still has, with
            // the same sources.
            let surface = self.surface_size;
            self.monotonic_chart()?
                .resize(area, previous_plot, Some(surface), &refs)
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        self.surface_size = (w, h);
        self.view_dirty = true;
        if plot_area.is_some() {
            self.sync_hitmap()?;
        }
        Ok(())
    }

    /// The plot rect the last plot-area resize gesture on a chart with
    /// monotonic series proposed, as JSON `{ x, y, width, height }` in
    /// document pixels, or `undefined` (#271). Read once: the element emits
    /// it as `figgy-plot-resize`, and the host applies it with
    /// `resizeMonotonic(width, height, sources, plotArea)`.
    ///
    #[wasm_bindgen(js_name = takePlotResizeRequest, unchecked_return_type = "FiggyRect | undefined")]
    pub fn take_plot_resize_request(&mut self) -> Result<Option<JsValue>, JsValue> {
        self.plot_resize_request
            .take()
            .map(|area| {
                to_js(&serde_json::json!({
                    "x": area.x,
                    "y": area.y,
                    "width": area.width,
                    "height": area.height,
                }))
            })
            .transpose()
    }

    /// Fits the chart's layout to its labels and titles and applies it
    /// (`Renderer::fit_layout`, #271). It can move the plot's edges, so it
    /// takes the sources of the chart's monotonic groups as
    /// `resizeMonotonic` does. A chart without monotonic series takes no
    /// argument: `chart.fitLayout()`; its range links without an exit
    /// then get the ones the layout chooses (#357), written by the frame
    /// that finds their GPU gather complete.
    #[wasm_bindgen(js_name = fitLayout)]
    pub fn fit_layout(
        &mut self,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggyMonotonicSource[]")] sources: Option<
            js_sys::Array,
        >,
    ) -> Result<(), JsValue> {
        let sources = sources.unwrap_or_default();
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        match self.monotonic {
            Some(_) => self.monotonic_chart()?.fit_layout(&refs).map_err(js_err)?,
            None => {
                let config = self.chart_config()?;
                let measure = renderer::CpuTextMeasure::for_style(&config.draw_style);
                let laid_out = renderer::layout::auto_layout(config, &measure);
                self.renderer
                    .chart_mut(self.chart_id)
                    .and_then(|mut chart| chart.set_config(laid_out))
                    .map_err(js_err)?;
                // The links' exits in the new layout (#357): written by
                // the frame that finds their gather complete.
                self.renderer
                    .chart_mut(self.chart_id)
                    .and_then(|mut chart| chart.fit_link_exits())
                    .map_err(js_err)?;
                self.request_host_redraw();
            }
        }
        self.sync_hitmap()
    }

    /// The chart's monotonic groups, each once, as a JSON array of names
    /// (#271): the groups whose sources `resizeMonotonic`, `fitLayout`
    /// and the monotonic exports take. Empty for a chart without them.
    ///
    #[wasm_bindgen(js_name = monotonicGroups, unchecked_return_type = "string[]")]
    pub fn monotonic_groups(&self) -> Result<JsValue, JsValue> {
        let mut groups: Vec<&str> = Vec::new();
        for series in self.chart_series()? {
            if let Some(monotonic) = series.monotonic()
                && !groups.contains(&monotonic.group.as_str())
            {
                groups.push(&monotonic.group);
            }
        }
        to_js(&groups)
    }

    /// The monotonic series that need their group's source before they
    /// can be drawn, as JSON `[{ series_id, group, change }]` (#271):
    /// series whose group was never supplied, which draw nothing until
    /// `setMonotonic` supplies it. A call that moves the mapping takes the
    /// source or is refused, so no other series is listed.
    ///
    #[wasm_bindgen(js_name = needsSource, unchecked_return_type = "FiggyMonotonicNeed[]")]
    pub fn needs_source(&self) -> Result<JsValue, JsValue> {
        let needs = match self.monotonic {
            Some(id) => self
                .renderer
                .monotonic_chart_ref(id)
                .and_then(|chart| chart.needs_source())
                .map_err(js_err)?,
            None => Vec::new(),
        };
        let list: Vec<serde_json::Value> = needs
            .iter()
            .map(|need| {
                serde_json::json!({
                    "series_id": need.series_id,
                    "group": need.group,
                    "change": format!("{:?}", need.change),
                })
            })
            .collect();
        to_js(&list)
    }

    /// [`Self::export_png`] with the sources of the chart's monotonic
    /// groups (#271), for an export at another scale than the screen's
    /// (which maps the plot to other device pixels): `sources` is an array
    /// of `{ group, start, interval, data, stride?, columns? }`, `data` as
    /// `setMonotonic` takes it. Each group is reduced for the export alone.
    /// The same borrow and gate rules as `exportPng`.
    #[wasm_bindgen(js_name = exportPngMonotonic)]
    pub async fn export_png_monotonic(
        &mut self,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let chart = self.monotonic_id()?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        let bytes = self
            .renderer
            .export_png(
                renderer::ExportSource::Monotonic {
                    chart,
                    monotonic: &refs,
                },
                renderer::ExportOptions::document(scale).with_clear(self.clear_color),
            )
            .await
            .map_err(js_err)?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }

    /// [`Self::export_svg`] with the sources of the chart's monotonic
    /// groups, as [`Self::export_png_monotonic`] takes them.
    #[wasm_bindgen(js_name = exportSvgMonotonic)]
    pub async fn export_svg_monotonic(
        &mut self,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
    ) -> Result<String, JsValue> {
        let chart = self.monotonic_id()?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        self.renderer
            .export_svg(
                renderer::ExportSource::Monotonic {
                    chart,
                    monotonic: &refs,
                },
                renderer::ExportOptions::document(scale).with_clear(self.clear_color),
            )
            .await
            .map_err(js_err)
    }

    /// [`Self::export_pdf`] with the sources of the chart's monotonic
    /// groups, as [`Self::export_png_monotonic`] takes them.
    #[wasm_bindgen(js_name = exportPdfMonotonic)]
    pub async fn export_pdf_monotonic(
        &mut self,
        scale: f32,
        #[wasm_bindgen(unchecked_param_type = "FiggyMonotonicSource[]")] sources: js_sys::Array,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        let chart = self.monotonic_id()?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        let bytes = self
            .renderer
            .export_pdf(
                renderer::ExportSource::Monotonic {
                    chart,
                    monotonic: &refs,
                },
                renderer::ExportOptions::document(scale).with_clear(self.clear_color),
            )
            .await
            .map_err(js_err)?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
}

fn group_ref(group: &LentGroup) -> MonotonicGroupRef<'_> {
    MonotonicGroupRef {
        group: &group.group,
        source: group.source.as_ref(),
    }
}

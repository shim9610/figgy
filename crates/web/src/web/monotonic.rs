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

/// Each group's update, in the order the call named them.
fn updates_json(updates: &[MonotonicUpdate]) -> Result<JsValue, JsValue> {
    let array = js_sys::Array::new();
    for update in updates {
        array.push(&update_json(update)?);
    }
    Ok(array.into())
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

/// `samples`, `{ group, data, stride?, columns? }`, as the new samples of
/// an append. They continue the grid of the full call: an append reads
/// neither the source's start nor its interval, and the samples carry none.
fn appended_group(samples: &JsValue) -> Result<LentGroup, JsValue> {
    let group = field(samples, "group")?
        .as_string()
        .ok_or_else(|| layout_error("the samples name their group"))?;
    if !field(samples, "start")?.is_undefined() || !field(samples, "interval")?.is_undefined() {
        return Err(layout_error(
            "appended samples continue the grid of setMonotonic: they take no start or interval",
        ));
    }
    let (stride, columns) = source_layout(samples)?;
    let source = AnySource::new(
        (f64::NAN, f64::NAN),
        &field(samples, "data")?,
        stride,
        columns.as_deref(),
    )?;
    Ok(LentGroup { group, source })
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

/// `range`, `[min, max]`, `"autoscale"` or `{ trailing: span }` (#587),
/// as the range `setMonotonic` sets.
fn monotonic_range(range: &JsValue) -> Result<MonotonicRange, JsValue> {
    if range.as_string().as_deref() == Some("autoscale") {
        return Ok(MonotonicRange::Autoscale);
    }
    if range.is_object() && !js_sys::Array::is_array(range) {
        let span = js_sys::Reflect::get(range, &JsValue::from_str("trailing"))
            .ok()
            .and_then(|span| span.as_f64());
        return match span {
            Some(span) => Ok(MonotonicRange::Trailing { span }),
            None => Err(layout_error(
                "the range is [x_min, x_max], \"autoscale\" or { trailing: span }",
            )),
        };
    }
    let pair = range
        .dyn_ref::<js_sys::Array>()
        .filter(|pair| pair.length() == 2)
        .and_then(|pair| Some((pair.get(0).as_f64()?, pair.get(1).as_f64()?)));
    match pair {
        Some((min, max)) => Ok(MonotonicRange::X { min, max }),
        None => Err(layout_error(
            "the range is [x_min, x_max], \"autoscale\" or { trailing: span }",
        )),
    }
}

impl ChartCtx<'_> {
    /// The monotonic chart the kernel shows; refused when it shows a
    /// general one (`setMonotonicDocument` first).
    pub(crate) fn monotonic_id(&self) -> Result<renderer::MonotonicChartId, JsValue> {
        self.c.monotonic.ok_or_else(|| {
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

    /// `fitLayout` on a monotonic chart (#271): the layout fit that takes
    /// the groups' sources. `sources` is parsed whatever the chart, as
    /// `fitLayout` always has; returns whether the kernel shows a monotonic
    /// chart, which this call then fitted.
    pub(crate) fn fit_monotonic_layout(
        &mut self,
        sources: Option<js_sys::Array>,
    ) -> Result<bool, JsValue> {
        let sources = sources.unwrap_or_default();
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        if self.c.monotonic.is_none() {
            return Ok(false);
        }
        self.monotonic_chart()?.fit_layout(&refs).map_err(js_err)?;
        Ok(true)
    }
}

impl ChartCtx<'_> {
    pub(crate) fn set_monotonic(
        &mut self,
        source: JsValue,
        range: JsValue,
    ) -> Result<JsValue, JsValue> {
        let range = monotonic_range(&range)?;
        let LentGroup { group, source } = lent_group(&source)?;
        let mut chart = self.monotonic_chart()?;
        let update =
            with_source!(source, s => chart.set_monotonic(&group, s, range)).map_err(js_err)?;
        self.sync_hitmap()?;
        update_json(&update)
    }

    pub(crate) fn append_monotonic(
        &mut self,
        samples: JsValue,
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let sliding = append_options(&options)?;
        let LentGroup { group, source } = appended_group(&samples)?;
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

    /// `setMonotonicGroups` (#618): the full call of every group in
    /// `sources`, which share an x axis, at once.
    pub(crate) fn set_monotonic_groups(
        &mut self,
        sources: js_sys::Array,
        range: JsValue,
    ) -> Result<JsValue, JsValue> {
        let range = monotonic_range(&range)?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        let updates = self
            .monotonic_chart()?
            .set_monotonic_groups(&refs, range)
            .map_err(js_err)?;
        self.sync_hitmap()?;
        updates_json(&updates)
    }

    /// `appendMonotonicGroups` (#618): the append call of every group in
    /// `samples`, each `{ group, data, stride?, columns? }`; with
    /// `sliding` they all move by the largest span among them.
    pub(crate) fn append_monotonic_groups(
        &mut self,
        samples: js_sys::Array,
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let sliding = append_options(&options)?;
        let mut groups = Vec::new();
        groups
            .try_reserve_exact(samples.length() as usize)
            .map_err(|_| layout_error("the monotonic samples could not be allocated"))?;
        for entry in samples.iter() {
            groups.push(appended_group(&entry)?);
        }
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        let updates = self
            .monotonic_chart()?
            .append_monotonic_groups(&refs, MonotonicAppend::new(sliding))
            .map_err(js_err)?;
        if sliding {
            // The slide moved the x range in the document.
            self.sync_hitmap()?;
        }
        updates_json(&updates)
    }

    pub(crate) fn set_monotonic_document(
        &mut self,
        config_json: JsValue,
        series_json: JsValue,
    ) -> Result<(), JsValue> {
        let mut config: renderer::Config = from_js(&config_json, "config_json")?;
        let series: Vec<SeriesConfig> = from_js(&series_json, "series_json")?;
        config.chart_area = self
            .renderer
            .chart(self.c.chart_id)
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
            .and_then(|mut chart| chart.resize(area, None, Some(self.c.surface_size), &[]));
        if let Err(error) = shown {
            self.renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        if let Some(previous) = self.c.monotonic.replace(id) {
            self.renderer
                .monotonic_chart(previous)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
        }
        self.set_selected_annotation(None);
        self.sync_hitmap()?;
        self.c.view_dirty = true;
        Ok(())
    }

    pub(crate) fn clear_monotonic_document(&mut self) -> Result<(), JsValue> {
        if let Some(id) = self.c.monotonic.take() {
            self.renderer
                .monotonic_chart(id)
                .and_then(|chart| chart.remove())
                .map_err(js_err)?;
            // A resize made while the monotonic chart was shown moved only
            // that chart: the general one is placed on the surface again.
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_display(Some(self.c.surface_size)))
                .map_err(js_err)?;
            self.set_selected_annotation(None);
            self.sync_hitmap()?;
            self.c.view_dirty = true;
        }
        Ok(())
    }

    pub(crate) fn resize_monotonic(
        &mut self,
        width: u32,
        height: u32,
        sources: js_sys::Array,
        plot_area: JsValue,
    ) -> Result<(), JsValue> {
        let (w, h) = (width.max(1), height.max(1));
        let plot_area = plot_rect(&plot_area)?;
        let groups = lent_groups(&sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        self.renderer.web_check_surface_size(w, h)?;
        let area = self.chart_config()?.chart_area.0;
        let previous_plot = match plot_area {
            Some(_) => self.chart_config()?.data_area().ok().map(|area| area.0),
            None => None,
        };
        self.monotonic_chart()?
            .resize(area, plot_area, Some((w, h)), &refs)
            .map_err(js_err)?;
        if let Err(error) = self.surface.resize(self.renderer, w, h) {
            // Atomic: the chart goes back to the surface it still has, with
            // the same sources.
            let surface = self.c.surface_size;
            self.monotonic_chart()?
                .resize(area, previous_plot, Some(surface), &refs)
                .map_err(js_err)?;
            return Err(js_err(error));
        }
        self.c.surface_size = (w, h);
        self.c.view_dirty = true;
        if plot_area.is_some() {
            self.sync_hitmap()?;
        }
        Ok(())
    }

    pub(crate) fn take_plot_resize_request(&mut self) -> Result<Option<JsValue>, JsValue> {
        self.c
            .plot_resize_request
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

    pub(crate) fn monotonic_groups(&self) -> Result<JsValue, JsValue> {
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

    pub(crate) fn needs_source(&self) -> Result<JsValue, JsValue> {
        let needs = match self.c.monotonic {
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

    /// [`ChartCtx::begin_export`] with the sources of the chart's
    /// monotonic groups, lent to this call only (M1).
    pub(crate) fn begin_export_monotonic(
        &mut self,
        format: ExportFormat,
        scale: f32,
        sources: &js_sys::Array,
    ) -> Result<ExportState, JsValue> {
        let chart = self.monotonic_id()?;
        let groups = lent_groups(sources)?;
        let refs: Vec<MonotonicGroupRef<'_>> = groups.iter().map(group_ref).collect();
        let source = renderer::ExportSource::Monotonic {
            chart,
            monotonic: &refs,
        };
        let options = renderer::ExportOptions::document(scale).with_clear(self.c.clear_color);
        ExportState::begin(self.renderer, format, source, options)
    }
}

fn group_ref(group: &LentGroup) -> MonotonicGroupRef<'_> {
    MonotonicGroupRef {
        group: &group.group,
        source: group.source.as_ref(),
    }
}

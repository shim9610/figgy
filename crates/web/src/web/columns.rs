//! Column registration, replacement and removal, and the demo data.

use super::*;

/// A vector series' component columns, its colour-map column or grid,
/// and whether it is the grid form.
pub(super) fn vector_columns(rt: &DataRenderType) -> Option<VectorColumns<'_>> {
    use renderer::data_config::{VectorColorMap, VectorComponents};
    let DataRenderType::Vector(VectorSeries {
        components, style, ..
    }) = rt
    else {
        return None;
    };
    Some(match components {
        VectorComponents::Points { u, v, w } => VectorColumns::Points {
            u,
            v,
            w: w.as_deref(),
            color: match style.color_map.as_ref() {
                Some(VectorColorMap::Column(column)) => Some(column),
                _ => None,
            },
        },
        VectorComponents::Grid { u, v } => VectorColumns::Grid {
            u,
            v,
            color: match style.color_map.as_ref() {
                Some(VectorColorMap::Grid(matrix)) => Some(matrix),
                _ => None,
            },
        },
        // #551: a variant this renderer does not know; covered by
        // `VectorComponents::ALL`. No columns.
        _ => return None,
    })
}

pub(super) enum VectorColumns<'a> {
    Points {
        u: &'a str,
        v: &'a str,
        /// The z component, drawn on a 3D chart only (#211).
        w: Option<&'a str>,
        color: Option<&'a str>,
    },
    Grid {
        u: &'a renderer::data_config::MatrixRef,
        v: &'a renderer::data_config::MatrixRef,
        color: Option<&'a renderer::data_config::MatrixRef>,
    },
}

/// Every column id a series' render type references (x/y + error refs).
pub(super) fn referenced_columns(cfg: &SeriesConfig) -> Vec<&str> {
    // The model's list (#160): records and ragged columns are resident
    // composites outside the column registry, so they are not visited; a
    // triangle mesh's index column is (#210), and `column_registered`
    // answers for it.
    let mut ids = Vec::new();
    cfg.visit_columns(&mut |id| ids.push(id));
    ids
}

pub(super) enum ColumnUploadSource<'a> {
    Scalar(&'a dyn ColumnSource),
    HiLo(&'a dyn HiLoColumnSource),
}

impl ChartCtx<'_> {}

/// An open chunked column upload (#311), returned by
/// `FiggyChart.beginColumnUpload`. It owns a mapped GPU staging buffer the
/// size of the column; `push` writes typed array chunks straight into it in
/// index order, and `commit(chart)` installs the column at once. Nothing is
/// registered before the commit. `cancel` (or dropping the handle with
/// `free()`) releases the staging buffer. After a commit, a cancel or a
/// commit that failed, the handle is closed and every call but `cancel`
/// throws with `code` `"upload_closed"`.
#[wasm_bindgen]
pub struct ColumnUploadHandle {
    upload: Option<renderer::ColumnUpload>,
    max_chunk_bytes: u64,
}

impl ColumnUploadHandle {
    fn open(&mut self) -> Result<&mut renderer::ColumnUpload, JsValue> {
        self.upload.as_mut().ok_or_else(|| {
            coded_error(
                "the column upload is closed: it was committed, cancelled or its commit failed",
                "upload_closed",
                [],
            )
        })
    }
}

#[wasm_bindgen]
impl ColumnUploadHandle {
    /// Write one chunk at value `offset`: a `Float32Array` for an `"f32"`
    /// upload, a `Float64Array` for an `"f64"` one, at most
    /// `max_chunk_bytes` bytes. Chunks arrive in order: `offset` must be
    /// `written()`, so a chunk that overlaps written values, leaves a gap
    /// or runs past the length is refused (`code` `"invalid_chunk"`), as is
    /// one of the other array type. A refused chunk changes nothing; the
    /// upload stays open. The array's values are read in place and written
    /// into the mapped staging buffer; nothing is copied on the way.
    pub fn push(
        &mut self,
        offset: f64,
        #[wasm_bindgen(unchecked_param_type = "Float32Array | Float64Array")] values: JsValue,
    ) -> Result<(), JsValue> {
        let max_chunk_bytes = self.max_chunk_bytes;
        push_chunk(self.open()?, max_chunk_bytes, offset, &values)
    }

    /// Install the column on `page`, the page that began the upload, as
    /// one atomic insert or replacement: the series of every chart that
    /// reads it redraw with the new values. Refused, changing nothing, when
    /// a value was not written (`"invalid_chunk"`), when `page` is not the
    /// page that began the upload or the column changed since (`"stale"`),
    /// or when the GPU
    /// cannot hold the column (the codes of `registerColumnF32`:
    /// `"budget_exceeded"`, `"pool_space"`, `"device_limit"`,
    /// `"allocation_failed"`). The handle is closed either way.
    pub fn commit(&mut self, page: &mut FiggyPage) -> Result<(), JsValue> {
        self.open()?;
        // Closed from here on, whatever the outcome.
        let Some(upload) = self.upload.take() else {
            return Err(web_error(
                "internal",
                "internal: an open column upload holds its upload",
            ));
        };
        page.renderer
            .commit_column_upload(upload)
            .map_err(column_upload_error)?;
        Ok(())
    }

    /// Abandon the upload and release its staging buffer. Nothing was
    /// registered. Calling it on a closed handle does nothing.
    pub fn cancel(&mut self) {
        self.upload = None;
    }

    /// Whether the upload is still open.
    #[wasm_bindgen(js_name = isOpen)]
    pub fn is_open(&self) -> bool {
        self.upload.is_some()
    }

    /// How many values were written: the offset of the next chunk.
    pub fn written(&self) -> f64 {
        self.upload
            .as_ref()
            .map_or(0.0, |upload| upload.written() as f64)
    }

    /// The column's length in values.
    pub fn length(&self) -> f64 {
        self.upload
            .as_ref()
            .map_or(0.0, |upload| upload.len() as f64)
    }
}

/// Write one typed array chunk at `offset` into `upload`'s mapped staging
/// (#311): the checks and codes of `ColumnUploadHandle.push`, which a
/// column transaction's `push` shares (#334).
fn push_chunk(
    upload: &mut renderer::ColumnUpload,
    max_chunk_bytes: u64,
    offset: f64,
    values: &JsValue,
) -> Result<(), JsValue> {
    let offset = js_safe_u64(offset, "offset")?;
    let chunk = JsStreamColumn::from_js(values).map_err(|_| {
        coded_error(
            &format!(
                "column upload {}: a chunk must be a Float32Array or Float64Array",
                upload.id()
            ),
            "invalid_chunk",
            [],
        )
    })?;
    let value_bytes = match chunk.encoding() {
        StreamEncoding::ScalarF32 => 4u64,
        StreamEncoding::HiLoF32 => 8u64,
    };
    let bytes = (chunk.len() as u64).saturating_mul(value_bytes);
    if bytes > max_chunk_bytes {
        return Err(coded_error(
            &format!(
                "column upload {}: the chunk holds {bytes} bytes, above max_chunk_bytes {max_chunk_bytes}",
                upload.id()
            ),
            "invalid_chunk",
            [],
        ));
    }
    upload
        .write_range(offset, chunk.source())
        .map_err(column_upload_error)
}

/// A chunked upload's error with its `code`: `"invalid_chunk"` for a
/// refused chunk or an incomplete commit, `"stale"` for a stale revision or
/// chart, and the column registration codes otherwise.
fn column_upload_error(error: renderer::FiggyError) -> JsValue {
    match &error {
        renderer::FiggyError::InvalidColumnUpload { .. } => {
            coded_error(&error.to_string(), "invalid_chunk", [])
        }
        renderer::FiggyError::StaleStateToken { .. } => {
            coded_error(&error.to_string(), "stale", [])
        }
        _ => column_registration_error(error),
    }
}

/// `max_chunk_bytes` as a positive byte count.
fn positive_chunk_bytes(max_chunk_bytes: f64) -> Result<u64, JsValue> {
    let max_chunk_bytes = js_safe_u64(max_chunk_bytes, "max_chunk_bytes")?;
    if max_chunk_bytes == 0 {
        return Err(web_error(
            "invalid_argument",
            "max_chunk_bytes must be positive",
        ));
    }
    Ok(max_chunk_bytes)
}

impl ChartCtx<'_> {}

/// The column a chunked upload or a transaction stage writes (#499):
/// `{ id, length, encoding, sourceRevision?, maxChunkBytes? }`.
/// `maxChunkBytes` is `beginColumnUpload`'s alone; a stage takes the
/// transaction's.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ColumnUploadSpec {
    id: String,
    length: f64,
    encoding: String,
    #[serde(default)]
    source_revision: Option<f64>,
    #[serde(default)]
    max_chunk_bytes: Option<f64>,
}

impl ColumnUploadSpec {
    /// The spec object `value`; anything else throws `code`
    /// `"invalid_argument"` naming the shape.
    fn read(value: &JsValue) -> Result<Self, JsValue> {
        let text = json_text(value, "column")?;
        serde_json::from_str(&text).map_err(|error| {
            web_error(
                "invalid_argument",
                format!(
                    "the column is {{ id, length, encoding, sourceRevision?, maxChunkBytes? }}: \
                     {error}"
                ),
            )
        })
    }
}

impl ChartCtx<'_> {
    // ---- chunked column upload (#311) ----
}

impl ChartCtx<'_> {
    // ---- column registry (explicit register / update / unregister) ----

    /// This chart's legend edits before column `id` is removed (#722): the
    /// general chart's next config, if its legend changes, and the shown
    /// monotonic chart's legend, written now through its editor (#468,
    /// #271), with the config it replaced. The renderer removes the series
    /// that read the column with the column.
    fn legend_before_removal(
        &mut self,
        removed: &dyn Fn(&str) -> bool,
    ) -> Result<LegendEdit, JsValue> {
        // The general chart's legend follows its cascade whether or not it
        // is shown, so it is current when a monotonic chart ends.
        let config = self
            .renderer
            .chart(self.c.chart_id)
            .map(|chart| chart.config())
            .map_err(js_err)?;
        let general = legend_after_removal(
            config,
            self.renderer
                .chart(self.c.chart_id)
                .map(|chart| chart.series())
                .map_err(js_err)?,
            removed,
            self.c.legend_auto_managed,
        )?
        .map(|next| (config.clone(), next));
        #[cfg_attr(not(feature = "monotonic"), allow(unused_mut))]
        let mut shown = None;
        #[cfg(feature = "monotonic")]
        if let Some(monotonic) = self.c.monotonic {
            let previous = self
                .renderer
                .monotonic_chart_ref(monotonic)
                .map(|chart| chart.config())
                .map_err(js_err)?;
            if let Some(next) = legend_after_removal(
                previous,
                self.renderer
                    .monotonic_chart_ref(monotonic)
                    .map(|chart| chart.series())
                    .map_err(js_err)?,
                removed,
                self.c.legend_auto_managed,
            )? {
                let previous = previous.clone();
                self.write_chart_config(next)?;
                shown = Some(previous);
            }
        }
        Ok(LegendEdit { general, shown })
    }

    /// Put back what [`Self::legend_before_removal`] wrote.
    fn undo_legend_edit(&mut self, edit: LegendEdit) -> Result<(), JsValue> {
        if let Some((previous, _)) = edit.general {
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_config(previous))
                .map_err(js_err)?;
        }
        if let Some(previous) = edit.shown {
            self.write_chart_config(previous)?;
        }
        Ok(())
    }
}

/// One chart's legend edits around a column removal.
struct LegendEdit {
    /// The general chart's (previous, next) config.
    general: Option<(renderer::Config, renderer::Config)>,
    /// The shown monotonic chart's previous config, its next one written.
    shown: Option<renderer::Config>,
}

impl FiggyPage {
    /// Remove column `id` from the page (#722): every series of every chart
    /// that reads it goes with it, and every chart's auto-managed legend
    /// drops their rows (a freely edited legend keeps its text). Nothing
    /// changes when the removal fails. Returns whether the column existed.
    pub(crate) fn remove_page_column(&mut self, id: &str) -> Result<bool, JsValue> {
        if self.renderer.logical_column(id).is_none() {
            return Ok(false);
        }
        let removed = self.remove_page_columns_with(&|column| column == id, |renderer| {
            renderer.remove_column(id).map(usize::from)
        })?;
        if removed == 0 {
            return Ok(false);
        }
        if self.renderer.pool().slot(id).is_some() {
            return Err(web_error(
                "internal",
                "internal: the renderer reported a removed column that is still in the pool",
            ));
        }
        Ok(true)
    }

    /// Remove columns `ids` from the page in one renderer transaction
    /// (#794), with [`Self::remove_page_column`]'s cascade and legend
    /// edits, each chart's legend edited once. All or nothing: an id twice,
    /// a reserved column or a streamed source refuses the call. Returns how
    /// many of the ids were registered and removed.
    pub(crate) fn remove_page_columns(&mut self, ids: &[&str]) -> Result<usize, JsValue> {
        if !ids
            .iter()
            .any(|id| self.renderer.logical_column(id).is_some())
        {
            // Nothing registered: the renderer still refuses an id twice.
            return self.renderer.remove_columns(ids).map_err(js_err);
        }
        let removed = self
            .remove_page_columns_with(&|column| ids.contains(&column), |renderer| {
                renderer.remove_columns(ids)
            })?;
        if ids.iter().any(|id| self.renderer.pool().slot(id).is_some()) {
            return Err(web_error(
                "internal",
                "internal: the renderer reported a removed column that is still in the pool",
            ));
        }
        Ok(removed)
    }

    /// The legend edits of every chart for the columns `removed`
    /// recognizes, then `remove`; every edit is undone when either fails.
    fn remove_page_columns_with(
        &mut self,
        removed: &dyn Fn(&str) -> bool,
        remove: impl FnOnce(&mut renderer::Renderer) -> renderer::Result<usize>,
    ) -> Result<usize, JsValue> {
        // One edit per chart: the one `Vec` this call names, sized by the
        // charts on the page.
        let mut edits = Vec::new();
        edits.try_reserve_exact(self.charts.len()).map_err(js_err)?;
        let mut failed = None;
        for index in 0..self.charts.len() {
            // A radial chart draws no column: its edit changes nothing.
            let edit = match self.chart_at(index) {
                Some(mut chart) => chart.legend_before_removal(removed),
                None => Ok(LegendEdit {
                    general: None,
                    shown: None,
                }),
            };
            match edit {
                Ok(edit) => edits.push(edit),
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            }
        }
        if failed.is_none() {
            for (index, edit) in edits.iter().enumerate() {
                if let Some((_, next)) = &edit.general {
                    let Some(chart_id) = self.charts[index].state().map(|state| state.chart_id)
                    else {
                        continue;
                    };
                    if let Err(error) = self
                        .renderer
                        .chart_mut(chart_id)
                        .and_then(|mut chart| chart.set_config(next.clone()))
                    {
                        failed = Some(js_err(error));
                        break;
                    }
                }
            }
        }
        let result = match failed {
            Some(error) => Err(error),
            None => remove(&mut self.renderer).map_err(js_err),
        };
        match result {
            Ok(count) => Ok(count),
            Err(error) => {
                // Every chart's document goes back as it was.
                for (index, edit) in edits.into_iter().enumerate() {
                    if let Some(mut chart) = self.chart_at(index) {
                        chart.undo_legend_edit(edit)?;
                    }
                }
                Err(error)
            }
        }
    }
}

#[cfg(feature = "debug-api")]
impl ChartCtx<'_> {
    pub(crate) fn load_demo(&mut self) -> Result<(), JsValue> {
        // The demo's line series live on the general chart; a monotonic
        // chart shown instead takes its series through its own calls.
        if self.c.monotonic.is_some() {
            return Err(web_error(
                "monotonic_chart",
                "load_demo draws on the general chart: call clear_monotonic_document first",
            ));
        }
        let (xs, ys) = renderer::demo::sine_data(512);
        let (ts, vs) = renderer::demo::rc_data(512);

        let demo_x = BorrowedCastF32Column::new(&xs);
        let demo_sin = BorrowedCastF32Column::new(&ys);
        let demo_t = BorrowedCastF32Column::new(&ts);
        let demo_rc = BorrowedCastF32Column::new(&vs);
        let declarations = prepare_demo_declarations(
            self.chart_config()?,
            self.chart_series()?,
            self.c.cycle,
            self.c.color_seq,
        )
        .map_err(|error| web_error("allocation_failed", error))?;
        for item in &declarations.series {
            for id in referenced_columns(item) {
                // Every column a demo series reads is either one of the
                // demo's own or already registered.
                if !DEMO_COLUMN_IDS.contains(&id) && !self.renderer.web_column_registered(id) {
                    return Err(web_error(
                        "unknown_column",
                        format!(
                            "series '{}' references unregistered column '{id}'",
                            item.series_id
                        ),
                    ));
                }
            }
        }
        self.renderer
            .preflight_chart_styles(&declarations.series)
            .map_err(js_err)?;
        let PreparedDemoDeclarations {
            config,
            series,
            color_seq,
        } = declarations;
        let guard = self
            .renderer
            .chart_mut(self.c.chart_id)
            .and_then(|chart| {
                chart.begin_replace_columns(
                    [
                        (DEMO_COLUMN_IDS[0], &demo_x as &dyn ColumnSource),
                        (DEMO_COLUMN_IDS[1], &demo_sin),
                        (DEMO_COLUMN_IDS[2], &demo_t),
                        (DEMO_COLUMN_IDS[3], &demo_rc),
                    ],
                    move |pool| {
                        let mut chart = Chart::new(config);
                        chart.auto_fit_x(pool, "demo_x", 0.02)?;
                        chart.auto_fit_y(pool, "demo_sin", 0.10)?;
                        Ok((chart.config().clone(), series))
                    },
                )
            })
            .map_err(js_err)?;

        #[cfg(test)]
        if LOAD_DEMO_ABORT_BEFORE_RENDERER_COMMIT.with(Cell::get) {
            return Err(web_error(
                "internal",
                "injected load_demo abort before renderer commit",
            ));
        }

        guard.commit();
        self.c.color_seq = color_seq;
        Ok(())
    }
}

/// `config` after removing column `id` removes the series of `series`
/// that read it, as `removeColumn` keeps the legend: an auto-managed
/// legend drops the rows of the removed series (the series a symbol names,
/// or, for a symbol that names none, the series at its position); a freely
/// edited one keeps its text and restyles its symbols. `None` when no
/// series reads the column, so the document stays as it is.
fn legend_after_removal(
    config: &renderer::Config,
    series: &[SeriesConfig],
    removed: &dyn Fn(&str) -> bool,
    auto_managed: bool,
) -> Result<Option<renderer::Config>, JsValue> {
    let mut keep = Vec::new();
    keep.try_reserve(series.len()).map_err(js_err)?;
    keep.extend(
        series
            .iter()
            .map(|cfg| !referenced_columns(cfg).into_iter().any(removed)),
    );
    if keep.iter().all(|keep| *keep) {
        return Ok(None);
    }
    let mut next_config = config.clone();
    if auto_managed {
        let content = &mut next_config.legend.content;
        for index in (0..renderer::config::legend_entry_count(content)).rev() {
            let gone = match renderer::config::legend_entry_series_id(content, index) {
                Some(series_id) => series
                    .iter()
                    .zip(&keep)
                    .any(|(cfg, keep)| !keep && cfg.series_id == series_id),
                None => keep.get(index).is_some_and(|keep| !keep),
            };
            if gone {
                renderer::config::remove_legend_entry(content, index);
            }
        }
        next_config.legend.visible = !next_config.legend.content.segments.is_empty();
    } else {
        let mut next_series = Vec::new();
        next_series.try_reserve(series.len()).map_err(js_err)?;
        next_series.extend(
            series
                .iter()
                .zip(&keep)
                .filter(|(_, keep)| **keep)
                .map(|(series, _)| series.clone()),
        );
        renderer::config::update_legend_symbols_preserving_text(
            &mut next_config.legend.content,
            &next_series,
            next_config.colorbar.as_ref().map(|bar| &bar.colormap),
        );
    }
    Ok(Some(next_config))
}

// ---- several chunked uploads and the chart state in one commit (#334) ----

/// An open column transaction (#334), returned by
/// `FiggyChart.beginColumnsTransaction`: several chunked uploads, each
/// with its own mapped GPU staging buffer, and optionally the chart's next
/// Config and Series, installed by `commit(chart)` together or not at all.
///
/// - `stage(chart, id, length, encoding, source_revision)` begins one
///   column's upload, as `beginColumnUpload` begins one, on the chart that
///   began the transaction. An id staged twice is refused.
/// - `push(id, offset, values)` writes a chunk into that column's staging,
///   in index order, with the checks and codes of `ColumnUploadHandle.push`.
/// - `setState(config, series?)` stages the next Config and,
///   when given, the next Series, which may read the staged columns.
/// - `commit(chart)` installs every column, the state and the picker in one
///   renderer transaction; `cancel()` releases every staging buffer.
///
/// A refused `stage`, `push` or `setState` changes nothing and leaves the
/// transaction open. After a commit, a cancel or a commit that failed, the
/// transaction is closed and every call but `cancel` throws with `code`
/// `"upload_closed"`. Every error carries `code` (the refusal's own, or
/// `"transaction_failed"` when it had none), `stage` (`"stage"`, `"push"`,
/// `"state"` or `"commit"`) and `column` (the id it concerns, or `null`); a
/// memory refusal keeps its `requested_bytes` and `limit_bytes` (and
/// `largest_free_bytes` and `total_free_bytes` where they apply). The number
/// of staged columns is not limited.
#[wasm_bindgen]
pub struct ColumnTransaction {
    /// The staged uploads in staging order: the transaction's one list.
    uploads: Vec<renderer::ColumnUpload>,
    /// The candidate Config and, when given, the candidate Series.
    state: Option<(renderer::Config, Option<Vec<SeriesConfig>>)>,
    /// The chart that began the transaction: only it stages and commits.
    chart_id: ChartId,
    max_chunk_bytes: u64,
    open: bool,
}

/// `error` with the column transaction step it failed at (#334): the
/// message names the step and the column, and the `Error` carries `stage`,
/// `column` (`null` when the refusal names none) and the `code` the error
/// had (`"transaction_failed"` when it had none). The cause's own fields,
/// such as a memory refusal's `requested_bytes` and `limit_bytes`, stay on
/// the error as they were.
fn transaction_error(stage: &str, column: Option<&str>, error: JsValue) -> JsValue {
    use wasm_bindgen::JsCast;
    let cause = match error.dyn_ref::<js_sys::Error>() {
        Some(error) => String::from(error.message()),
        None => error
            .as_string()
            .unwrap_or_else(|| "an error that is not a string".to_owned()),
    };
    let message = match column {
        Some(column) => format!("column transaction {stage} failed for column {column}: {cause}"),
        None => format!("column transaction {stage} failed: {cause}"),
    };
    let object = match error.dyn_into::<js_sys::Error>() {
        Ok(object) => {
            object.set_message(&message);
            object
        }
        Err(_) => js_sys::Error::new(&message),
    };
    let column = column.map_or(JsValue::NULL, JsValue::from_str);
    with_stage_fields(
        object,
        "transaction_failed",
        [("stage", JsValue::from_str(stage)), ("column", column)],
    )
}

impl ColumnTransaction {
    fn check_open(&self, stage: &str, column: Option<&str>) -> Result<(), JsValue> {
        if self.open {
            return Ok(());
        }
        Err(transaction_error(
            stage,
            column,
            coded_error(
                "the column transaction is closed: it was committed, cancelled or its commit failed",
                "upload_closed",
                [],
            ),
        ))
    }

    /// The chart that began the transaction, on `page`.
    fn chart<'p>(&self, page: &'p mut FiggyPage, stage: &str) -> Result<ChartCtx<'p>, JsValue> {
        if let Some(chart) = page.chart_by_id(self.chart_id) {
            return Ok(chart);
        }
        Err(transaction_error(
            stage,
            None,
            coded_error(
                "the column transaction was begun on another chart",
                "stale",
                [],
            ),
        ))
    }

    fn staged(&self, id: &str) -> Option<&renderer::ColumnUpload> {
        self.uploads.iter().find(|upload| upload.id() == id)
    }
}

#[wasm_bindgen]
impl ColumnTransaction {
    /// Stage a column on `chart`, the chart that began the transaction
    /// (#499: `{ id, length, encoding, sourceRevision? }`, the object
    /// `beginColumnUpload` takes without `maxChunkBytes`): `length` values
    /// of `encoding` (`"f32"` or `"f64"`), replacing the column at
    /// `sourceRevision` (`columnRevision(id)`, or `null` / absent for an
    /// id that is not registered). One GPU staging
    /// buffer of the column's size is created and held until the commit or
    /// the cancel, as `beginColumnUpload` creates one; the codes are its
    /// codes (`"stale"`, `"budget_exceeded"`, `"device_limit"`, …). An id
    /// already staged is refused (`"registration_failed"`), as are a
    /// streamed and a reserved id. The `<figgy-chart>` element passes its
    /// chart itself: there it is `stage(column)`.
    pub fn stage(
        &mut self,
        page: &mut FiggyPage,
        #[wasm_bindgen(unchecked_param_type = "FiggyColumnStage")] column: JsValue,
    ) -> Result<(), JsValue> {
        let spec = ColumnUploadSpec::read(&column)?;
        if spec.max_chunk_bytes.is_some() {
            return Err(web_error(
                "invalid_argument",
                "a stage takes the transaction's maxChunkBytes",
            ));
        }
        let (id, length, encoding, source_revision) = (
            spec.id.as_str(),
            spec.length,
            spec.encoding.as_str(),
            spec.source_revision,
        );
        let fail = |error| transaction_error("stage", Some(id), error);
        self.check_open("stage", Some(id))?;
        let chart = self.chart(page, "stage")?;
        if self.staged(id).is_some() {
            return Err(fail(column_registration_error(renderer::FiggyError::Pool(
                AllocError::DuplicateId(id.to_owned()),
            ))));
        }
        self.uploads
            .try_reserve(1)
            .map_err(|error| fail(js_err(error)))?;
        let upload = chart
            .renderer
            .web_begin_upload(id, length, encoding, source_revision)
            .map_err(fail)?;
        self.uploads.push(upload);
        Ok(())
    }

    /// Write one chunk of staged column `id` at value `offset`: a
    /// `Float32Array` for an `"f32"` column, a `Float64Array` for an `"f64"`
    /// one, at most `max_chunk_bytes` bytes, starting at `written(id)`.
    /// Refused with `code` `"invalid_chunk"` as `ColumnUploadHandle.push`
    /// refuses a chunk, and for an id that is not staged; a refused chunk
    /// changes nothing and the transaction stays open. The array is read in
    /// place into the mapped staging buffer; nothing is copied on the way.
    pub fn push(
        &mut self,
        id: &str,
        offset: f64,
        #[wasm_bindgen(unchecked_param_type = "Float32Array | Float64Array")] values: JsValue,
    ) -> Result<(), JsValue> {
        let fail = |error| transaction_error("push", Some(id), error);
        self.check_open("push", Some(id))?;
        let max_chunk_bytes = self.max_chunk_bytes;
        let Some(upload) = self.uploads.iter_mut().find(|upload| upload.id() == id) else {
            return Err(fail(coded_error(
                &format!("column {id} is not staged in this transaction"),
                "invalid_chunk",
                [],
            )));
        };
        push_chunk(upload, max_chunk_bytes, offset, &values).map_err(fail)
    }

    /// Stage the chart's next config (a `getConfig` object) and, when
    /// `series` is given, its next series (a `getSeries` array); without
    /// it the chart keeps its series. The commit installs them as
    /// `setConfig` followed by `setSeries` would, legend included, after
    /// checking them against the staged columns. A second call replaces
    /// the first. A value that does not read is refused here and the
    /// staged state stays as it was.
    #[wasm_bindgen(js_name = setState)]
    pub fn set_state(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "FiggyConfig")] config: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FiggySeriesConfig[]")] series: Option<
            JsValue,
        >,
    ) -> Result<(), JsValue> {
        let fail = |error| transaction_error("state", None, error);
        self.check_open("state", None)?;
        let config: renderer::Config = from_js(&config, "config").map_err(fail)?;
        let series = series
            .map(|series| from_js::<Vec<SeriesConfig>>(&series, "series"))
            .transpose()
            .map_err(fail)?;
        self.state = Some((config, series));
        Ok(())
    }

    /// Install every staged column and the staged state on `chart`, the
    /// chart that began the transaction, in one commit: the columns, the
    /// Config and Series and the picker publish together, or nothing
    /// changes — values, revisions, Config, Series, selection and the drawn
    /// pixels stay as they were. Refused when a column is not complete
    /// (`"invalid_chunk"`) or changed since it was staged (`"stale"`, its
    /// `column` named), when the GPU cannot hold the columns
    /// (`"budget_exceeded"`, `"pool_space"`, `"device_limit"`,
    /// `"allocation_failed"`), or when the state, or without one the
    /// chart's own Config and Series, does not hold against the staged
    /// columns (`stage` `"state"`, with the code the setters give). A
    /// monotonic chart takes no state here (`"monotonic_chart"`). The
    /// transaction is closed either way.
    pub fn commit(&mut self, page: &mut FiggyPage) -> Result<(), JsValue> {
        self.check_open("commit", None)?;
        // Closed whatever the commit does; dropping the uploads releases
        // their staging.
        self.open = false;
        let uploads = std::mem::take(&mut self.uploads);
        let state = self.state.take();
        self.chart(page, "commit")?
            .commit_column_transaction(uploads, state)
    }

    /// Abandon the transaction and release every staging buffer. Nothing
    /// was registered. Calling it on a closed transaction does nothing.
    pub fn cancel(&mut self) {
        self.open = false;
        self.uploads = Vec::new();
        self.state = None;
    }

    /// Whether the transaction is still open.
    #[wasm_bindgen(js_name = isOpen)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How many values of staged column `id` were written: the offset of
    /// its next chunk. `undefined` for an id that is not staged.
    pub fn written(&self, id: &str) -> Option<f64> {
        self.staged(id).map(|upload| upload.written() as f64)
    }

    /// The length in values of staged column `id`; `undefined` for an id
    /// that is not staged.
    pub fn length(&self, id: &str) -> Option<f64> {
        self.staged(id).map(|upload| upload.len() as f64)
    }

    /// How many columns are staged.
    #[wasm_bindgen(js_name = stagedCount)]
    pub fn staged_count(&self) -> f64 {
        self.uploads.len() as f64
    }

    /// Whether a state was staged with `setState`.
    #[wasm_bindgen(js_name = hasState)]
    pub fn has_state(&self) -> bool {
        self.state.is_some()
    }
}

impl ChartCtx<'_> {
    /// The commit of a column transaction (#334): name the column a
    /// refused upload is, prepare the state as `setConfig` and
    /// `setSeries` would, then install the uploads and the state in one
    /// renderer transaction (`Renderer::commit_column_uploads`).
    fn commit_column_transaction(
        &mut self,
        uploads: Vec<renderer::ColumnUpload>,
        state: Option<(renderer::Config, Option<Vec<SeriesConfig>>)>,
    ) -> Result<(), JsValue> {
        // Every upload as the renderer checks it at commit, one at a time,
        // so the refusal names its column; the renderer checks them again.
        for upload in &uploads {
            self.renderer.check_column_upload(upload).map_err(|error| {
                transaction_error("commit", Some(upload.id()), column_upload_error(error))
            })?;
        }
        let state_error = |error| transaction_error("state", None, error);
        let mut legend_written = false;
        let mut new_series_len = None;
        let state = match state {
            None => None,
            Some(_) if self.c.monotonic.is_some() => {
                return Err(state_error(coded_error(
                    "a monotonic chart takes its config and series through its own calls; \
                     commit the columns without a state",
                    "monotonic_chart",
                    [],
                )));
            }
            Some((mut config, series)) => {
                // As `set_config` with the chart's series, then, for new
                // series, as `set_series`.
                let current = self.chart_series().map_err(state_error)?;
                legend_written = self
                    .follow_config_legend(&mut config, current)
                    .map_err(state_error)?;
                let mut series = match series {
                    Some(series) => {
                        if self.c.legend_auto_managed && !legend_written {
                            super::chart::follow_series_legend(&mut config, &series);
                        }
                        new_series_len = Some(series.len());
                        series
                    }
                    None => current.to_vec(),
                };
                super::chart::place_feynman_vertices(&mut series).map_err(state_error)?;
                self.renderer
                    .preflight_chart_styles(&series)
                    .map_err(|error| state_error(js_err(error)))?;
                // The shader set the state needs is admitted first, as
                // `ChartMut::set_state` does (#299).
                self.renderer.require_shaders_for(&config);
                Some((config, series))
            }
        };
        let annotations_replaced = match &state {
            Some((config, _)) => self.annotations_replaced_by(config).map_err(state_error)?,
            None => false,
        };
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.commit_column_uploads(uploads, state))
            .map_err(|error| match error {
                renderer::FiggyError::InvalidConfig { .. }
                | renderer::FiggyError::InvalidSeriesConfig { .. }
                | renderer::FiggyError::UnknownColumn { .. }
                | renderer::FiggyError::ColumnNotResident { .. } => state_error(js_err(error)),
                _ => transaction_error("commit", None, column_upload_error(error)),
            })?;
        if legend_written {
            self.c.legend_auto_managed = false;
        }
        if let Some(len) = new_series_len {
            self.c.color_seq = len.max(self.c.color_seq);
        }
        if annotations_replaced {
            self.set_selected_annotation(None);
        }
        self.sync_hitmap()
    }
}

impl ChartCtx<'_> {
    pub(crate) fn begin_columns_transaction(
        &self,
        max_chunk_bytes: f64,
    ) -> Result<ColumnTransaction, JsValue> {
        let max_chunk_bytes = positive_chunk_bytes(max_chunk_bytes)?;
        Ok(ColumnTransaction {
            uploads: Vec::new(),
            state: None,
            chart_id: self.c.chart_id,
            max_chunk_bytes,
            open: true,
        })
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait ColumnsPage {
    fn web_upsert_column_atomic(
        &mut self,
        id: &str,
        source: ColumnUploadSource<'_>,
    ) -> Result<(), JsValue>;
    fn web_commit_column_batch<S: ColumnSource>(
        &mut self,
        ids: &[String],
        adapters: &[S],
    ) -> Result<(), JsValue>;
    fn web_begin_upload(
        &self,
        id: &str,
        length: f64,
        encoding: &str,
        source_revision: Option<f64>,
    ) -> Result<renderer::ColumnUpload, JsValue>;
    fn web_begin_column_upload(&mut self, column: JsValue) -> Result<ColumnUploadHandle, JsValue>;
    fn web_column_revision(&self, id: &str) -> Option<f64>;
    fn web_register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue>;
    fn web_register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue>;
    fn web_register_columns_f32(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float32Array,
        values_per_column: usize,
    ) -> Result<(), JsValue>;
    fn web_register_columns_f64(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float64Array,
        values_per_column: usize,
    ) -> Result<(), JsValue>;
    fn web_update_register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue>;
    fn web_update_register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue>;
    fn web_register_record(&mut self, id: &str, fields: JsValue) -> Result<(), JsValue>;
    fn web_register_ragged(
        &mut self,
        id: &str,
        values: js_sys::Float64Array,
        offsets: js_sys::Float64Array,
    ) -> Result<(), JsValue>;
    fn web_register_triangles(
        &mut self,
        id: &str,
        indices: js_sys::Uint32Array,
    ) -> Result<(), JsValue>;
    fn web_remove_triangles(&mut self, id: &str) -> Result<bool, JsValue>;
    fn web_register_tree(&mut self, id: &str, parents: js_sys::Uint32Array) -> Result<(), JsValue>;
    fn web_remove_tree(&mut self, id: &str) -> Result<bool, JsValue>;
    fn web_register_flow(
        &mut self,
        id: &str,
        from: js_sys::Uint32Array,
        to: js_sys::Uint32Array,
        weight: js_sys::Float64Array,
    ) -> Result<(), JsValue>;
    fn web_remove_flow(&mut self, id: &str) -> Result<bool, JsValue>;
    fn web_register_fish(
        &mut self,
        id: &str,
        rows: js_sys::Float64Array,
        times: u32,
    ) -> Result<(), JsValue>;
    fn web_remove_fish(&mut self, id: &str) -> Result<bool, JsValue>;
    fn web_upsert_row_set(&mut self, id: &str, rows: js_sys::Uint32Array) -> Result<(), JsValue>;
    fn web_remove_row_set(&mut self, id: &str) -> Result<bool, JsValue>;
}

impl ColumnsPage for WindowedRenderer<'static> {
    fn web_upsert_column_atomic(
        &mut self,
        id: &str,
        source: ColumnUploadSource<'_>,
    ) -> Result<(), JsValue> {
        let guard = match source {
            ColumnUploadSource::Scalar(source) => self.begin_upsert_column(id, source),
            ColumnUploadSource::HiLo(source) => self.begin_upsert_hilo_column(id, source),
        }
        .map_err(column_registration_error)?;
        guard.commit();
        Ok(())
    }

    fn web_commit_column_batch<S: ColumnSource>(
        &mut self,
        ids: &[String],
        adapters: &[S],
    ) -> Result<(), JsValue> {
        let mut refs: Vec<(&str, &dyn ColumnSource)> = Vec::new();
        refs.try_reserve_exact(ids.len()).map_err(js_err)?;
        refs.extend(
            ids.iter()
                .zip(adapters)
                .map(|(id, adapter)| (id.as_str(), adapter as &dyn ColumnSource)),
        );
        self.add_columns(&refs).map_err(column_registration_error)?;
        Ok(())
    }

    fn web_begin_upload(
        &self,
        id: &str,
        length: f64,
        encoding: &str,
        source_revision: Option<f64>,
    ) -> Result<renderer::ColumnUpload, JsValue> {
        let encoding = match encoding {
            "f32" => StreamEncoding::ScalarF32,
            "f64" => StreamEncoding::HiLoF32,
            other => {
                return Err(web_error(
                    "invalid_argument",
                    format!("column upload {id}: encoding {other:?} is not \"f32\" or \"f64\""),
                ));
            }
        };
        let length = usize::try_from(js_safe_u64(length, "length")?).map_err(|_| {
            web_error(
                "invalid_argument",
                format!("column upload {id}: length is too large"),
            )
        })?;
        let expected_revision = source_revision
            .map(|revision| js_safe_u64(revision, "source_revision"))
            .transpose()?;
        self.begin_column_upload(id, length, encoding, expected_revision)
            .map_err(column_upload_error)
    }

    fn web_begin_column_upload(&mut self, column: JsValue) -> Result<ColumnUploadHandle, JsValue> {
        let spec = ColumnUploadSpec::read(&column)?;
        let max_chunk_bytes = spec.max_chunk_bytes.ok_or_else(|| {
            web_error("invalid_argument", "beginColumnUpload needs maxChunkBytes")
        })?;
        let max_chunk_bytes = positive_chunk_bytes(max_chunk_bytes)?;
        let upload =
            self.web_begin_upload(&spec.id, spec.length, &spec.encoding, spec.source_revision)?;
        Ok(ColumnUploadHandle {
            upload: Some(upload),
            max_chunk_bytes,
        })
    }

    fn web_column_revision(&self, id: &str) -> Option<f64> {
        self.column_revision(id).map(|revision| revision as f64)
    }

    fn web_register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue> {
        validate_column_registry_action(
            self.logical_column(id).is_some(),
            ColumnRegistryAction::Register,
        )
        .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        validate_column_data_len(data.length() as usize)
            .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        let column = JsF32StreamSource::new(data);
        self.web_upsert_column_atomic(id, ColumnUploadSource::Scalar(&column))
    }

    fn web_register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        validate_column_registry_action(
            self.logical_column(id).is_some(),
            ColumnRegistryAction::Register,
        )
        .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        validate_column_data_len(data.length() as usize)
            .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        let column = JsF64StreamSource::new(data);
        self.web_upsert_column_atomic(id, ColumnUploadSource::HiLo(&column))
    }

    fn web_register_columns_f32(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float32Array,
        values_per_column: usize,
    ) -> Result<(), JsValue> {
        validate_column_batch(
            |id| self.logical_column(id).is_some(),
            &ids,
            values_per_column,
            data.length() as usize,
        )
        .map_err(|error| web_error("invalid_argument", error))?;
        // Each column is a view of `data` (`subarray`), read in place.
        let mut adapters = Vec::new();
        adapters.try_reserve_exact(ids.len()).map_err(js_err)?;
        let per = values_per_column as u32;
        adapters.extend(
            (0..ids.len() as u32)
                .map(|i| JsF32StreamSource::new(data.subarray(i * per, (i + 1) * per))),
        );
        self.web_commit_column_batch(&ids, &adapters)
    }

    fn web_register_columns_f64(
        &mut self,
        ids: Vec<String>,
        data: js_sys::Float64Array,
        values_per_column: usize,
    ) -> Result<(), JsValue> {
        validate_column_batch(
            |id| self.logical_column(id).is_some(),
            &ids,
            values_per_column,
            data.length() as usize,
        )
        .map_err(|error| web_error("invalid_argument", error))?;
        // Each column is a view of `data` (`subarray`), read in place.
        let mut adapters = Vec::new();
        adapters.try_reserve_exact(ids.len()).map_err(js_err)?;
        let per = values_per_column as u32;
        adapters.extend(
            (0..ids.len() as u32)
                .map(|i| JsF64StreamSource::new(data.subarray(i * per, (i + 1) * per))),
        );
        self.web_commit_column_batch(&ids, &adapters)
    }

    fn web_update_register_column_f32(
        &mut self,
        id: &str,
        data: js_sys::Float32Array,
    ) -> Result<(), JsValue> {
        validate_column_registry_action(
            self.logical_column(id).is_some(),
            ColumnRegistryAction::Update,
        )
        .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        validate_column_data_len(data.length() as usize)
            .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        let column = JsF32StreamSource::new(data);
        self.web_upsert_column_atomic(id, ColumnUploadSource::Scalar(&column))
    }

    fn web_update_register_column_f64(
        &mut self,
        id: &str,
        data: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        validate_column_registry_action(
            self.logical_column(id).is_some(),
            ColumnRegistryAction::Update,
        )
        .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        validate_column_data_len(data.length() as usize)
            .map_err(|reason| web_error("invalid_argument", format!("column '{id}' {reason}")))?;
        let column = JsF64StreamSource::new(data);
        self.web_upsert_column_atomic(id, ColumnUploadSource::HiLo(&column))
    }

    fn web_register_record(&mut self, id: &str, fields: JsValue) -> Result<(), JsValue> {
        use renderer::{BOX_PLOT_RECORD, MAX_RECORD_FIELDS};
        use wasm_bindgen::JsCast;

        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("record '{id}': the id is a registered column"),
            ));
        }
        let object: &js_sys::Object = fields.dyn_ref().ok_or_else(|| {
            web_error(
                "invalid_argument",
                format!(
                    "record '{id}': fields must be an object of typed arrays keyed by field name"
                ),
            )
        })?;
        for key in js_sys::Object::keys(object).iter() {
            let name = key.as_string().unwrap_or_default();
            if !BOX_PLOT_RECORD.iter().any(|(field, _)| *field == name) {
                return Err(web_error(
                    "wrong_kind",
                    format!("record '{id}': '{name}' is not a field of the box plot record"),
                ));
            }
        }
        let mut columns: [Option<JsStreamColumn>; MAX_RECORD_FIELDS] = Default::default();
        let mut names = [""; MAX_RECORD_FIELDS];
        let mut count = 0usize;
        for &(name, _) in BOX_PLOT_RECORD {
            let value = js_sys::Reflect::get(object, &JsValue::from_str(name))?;
            if value.is_undefined() || value.is_null() {
                continue;
            }
            let column = JsStreamColumn::from_js(&value).map_err(|_| {
                web_error(
                    "invalid_argument",
                    format!("record '{id}': field '{name}' must be a Float32Array or Float64Array"),
                )
            })?;
            columns[count] = Some(column);
            names[count] = name;
            count += 1;
        }
        let Some(placeholder) = columns[0].as_ref() else {
            return Err(web_error(
                "invalid_argument",
                format!("record '{id}': a record needs at least one field"),
            ));
        };
        let placeholder = placeholder.column_source();
        let sources: [(&str, &dyn ColumnSource); MAX_RECORD_FIELDS] = std::array::from_fn(|i| {
            (
                names[i],
                columns[i]
                    .as_ref()
                    .map_or(placeholder, JsStreamColumn::column_source),
            )
        });
        let source = renderer::RecordSource {
            schema: BOX_PLOT_RECORD,
            fields: &sources[..count],
        };
        self.upsert_record(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_register_ragged(
        &mut self,
        id: &str,
        values: js_sys::Float64Array,
        offsets: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("ragged column '{id}': the id is a registered column"),
            ));
        }
        let values = JsF64StreamSource::new(values);
        let offsets = JsF64StreamSource::new(offsets);
        let source = renderer::RaggedSource {
            values: &values,
            offsets: &offsets,
        };
        self.upsert_ragged(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_register_triangles(
        &mut self,
        id: &str,
        indices: js_sys::Uint32Array,
    ) -> Result<(), JsValue> {
        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("triangle index column '{id}': the id is a registered column"),
            ));
        }
        let indices = JsU32Column::new(indices);
        let source = renderer::TriangleSource { indices: &indices };
        self.upsert_triangles(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_remove_triangles(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_triangles(id).map_err(column_registration_error)
    }

    fn web_register_tree(&mut self, id: &str, parents: js_sys::Uint32Array) -> Result<(), JsValue> {
        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("tree column '{id}': the id is a registered column"),
            ));
        }
        let parents = JsU32Column::new(parents);
        let source = renderer::TreeSource { parent: &parents };
        self.upsert_tree(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_remove_tree(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_tree(id).map_err(column_registration_error)
    }

    fn web_register_flow(
        &mut self,
        id: &str,
        from: js_sys::Uint32Array,
        to: js_sys::Uint32Array,
        weight: js_sys::Float64Array,
    ) -> Result<(), JsValue> {
        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("flow column '{id}': the id is a registered column"),
            ));
        }
        let from = JsU32Column::new(from);
        let to = JsU32Column::new(to);
        let weight = JsF64StreamSource::new(weight);
        let source = renderer::FlowSource {
            from: &from,
            to: &to,
            weight: &weight,
        };
        self.upsert_flow(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_remove_flow(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_flow(id).map_err(column_registration_error)
    }

    fn web_register_fish(
        &mut self,
        id: &str,
        rows: js_sys::Float64Array,
        times: u32,
    ) -> Result<(), JsValue> {
        if self.logical_column(id).is_some() {
            return Err(web_error(
                "duplicate_id",
                format!("fish column '{id}': the id is a registered column"),
            ));
        }
        let rows = JsF64StreamSource::new(rows);
        let source = renderer::FishSource {
            rows: &rows,
            times: times as usize,
        };
        self.upsert_fish(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_upsert_row_set(&mut self, id: &str, rows: js_sys::Uint32Array) -> Result<(), JsValue> {
        let rows = JsU32Column::new(rows);
        let source = renderer::RowSetSource { rows: &rows };
        self.upsert_row_set(id, &source)
            .map_err(column_registration_error)?;
        Ok(())
    }

    fn web_remove_fish(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_fish(id).map_err(column_registration_error)
    }

    fn web_remove_row_set(&mut self, id: &str) -> Result<bool, JsValue> {
        self.remove_row_set(id).map_err(column_registration_error)
    }
}

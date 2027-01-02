//! Hover, picking, selection and pointer interaction.

use super::*;

/// The column words one selection-details read has fetched so far (#722).
/// The details are worked out synchronously against these words; a word
/// they need and do not have is listed in `missing` and the pass ends, so
/// the page submits those words with `begin_read_column_words`, lets the
/// read resolve without the renderer, and works the details out again.
/// Kept for one `selectionDetails` call and dropped with it; the two `Vec`s
/// hold the selected samples only (#722 PR list).
#[derive(Default)]
pub(crate) struct SelectionReads {
    known: Vec<(ReadKey, [u8; 8])>,
    missing: Vec<(renderer::ColumnHandle, usize)>,
}

/// A read's identity: its handle's allocation (generation, offset and
/// length) and the value index. A handle the pool issued since is another
/// key, so a column that moved between two passes is read again.
type ReadKey = (u32, u64, usize, usize);

fn read_key(handle: renderer::ColumnHandle, index: usize) -> ReadKey {
    (
        handle.generation(),
        handle.offset(),
        handle.len_values(),
        index,
    )
}

impl SelectionReads {
    /// The words of `reads`, decoded, when every one was fetched; else
    /// the ones not fetched are listed and `Err` ends the pass.
    fn lanes<T>(
        &mut self,
        reads: &[(renderer::ColumnHandle, usize)],
        decode: fn([u8; 8]) -> T,
    ) -> Result<Vec<T>, JsValue> {
        let mut out = Vec::with_capacity(reads.len());
        for &(handle, index) in reads {
            let key = read_key(handle, index);
            match self.known.iter().find(|(known, _)| *known == key) {
                Some((_, word)) => out.push(decode(*word)),
                None => {
                    if !self.missing.iter().any(|&(h, i)| read_key(h, i) == key) {
                        self.missing.push((handle, index));
                    }
                }
            }
        }
        if out.len() == reads.len() {
            Ok(out)
        } else {
            Err(web_error("pending", "the selection's words are being read"))
        }
    }

    /// The reads the last pass needed and did not have, now submitted.
    pub(crate) fn take_missing(&mut self) -> Vec<(renderer::ColumnHandle, usize)> {
        std::mem::take(&mut self.missing)
    }

    /// Record the words a read of `reads` returned, in order.
    pub(crate) fn add(&mut self, reads: &[(renderer::ColumnHandle, usize)], words: &[[u8; 8]]) {
        self.known.extend(
            reads
                .iter()
                .zip(words)
                .map(|(&(handle, index), &word)| (read_key(handle, index), word)),
        );
    }
}

pub(in crate::web) mod selection_details;

/// The point style of a series that draws markers, whichever variant
/// carries it.
pub(super) fn scatter_style(rt: &DataRenderType) -> Option<&renderer::DataScatterStyleConfig> {
    match rt {
        DataRenderType::Xy(renderer::data_config::XySeries { scatter: Some(scatter), .. }) => Some(scatter),
        // A ternary series' markers, when it draws them.
        DataRenderType::Ternary(TernarySeries { scatter, .. }) => scatter.as_ref(),
        DataRenderType::Xy(renderer::data_config::XySeries { scatter: None, .. })
        | DataRenderType::Histogram(_)
        | DataRenderType::CategoryBars(_)
        | DataRenderType::BoxPlot(_)
        | DataRenderType::RangeBars(_)
        | DataRenderType::RangeLinks(_)
        | DataRenderType::Ribbon(_)
        // A radar vertex maps no value to its marker.
        | DataRenderType::Radar(_)
        // A streamline has no markers; its colour column colours the line.
        | DataRenderType::Streamlines(_)
        // Nor has a parallel series; its colour column colours the rows.
        | DataRenderType::Parallel(_)
        // An energy level is a stroke, never a marker (#203).
        | DataRenderType::EnergyLevels(_)
        // A mesh is a field over triangles (#210): no markers.
        | DataRenderType::TriMesh(_)
        // A polygon is a filled area (#650): no markers.
        | DataRenderType::Polygons(_)
        // A fish band is a filled area (#674): no markers.
        | DataRenderType::Fish(_)
        // Edges join markers of their node series (#669): none of their own.
        | DataRenderType::Edges(_)
        // A molecule's colours are computed per atom (#560): no markers.
        | DataRenderType::Molecule(_)
        // A cartoon's sections are computed per residue (#562): no markers.
        | DataRenderType::Cartoon(_)
        | DataRenderType::Feynman(_)
        // A monotonic series draws a line, no markers (#271).
        | DataRenderType::MonotonicLine(_)
        // A tree's node dots are a style of the tree (#646), mapped by
        // nothing.
        | DataRenderType::Tree(_)
        | DataRenderType::Field(_)
        | DataRenderType::RgbImage(_)
        | DataRenderType::ChannelImage(_)
        | DataRenderType::Vector(_) => None,
        _ => None,
    }
}

impl ChartCtx<'_> {
    pub(crate) fn set_active_layer(&mut self, layer: JsValue) -> Result<JsValue, JsValue> {
        let layer: renderer::LayerRef =
            serde_json::from_str(&value_text(&layer, "layer")?).map_err(js_err)?;
        let stored = match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => {
                self.renderer
                    .monotonic_chart(id)
                    .and_then(|mut chart| {
                        chart.edit_config(|editor| editor.set_active_layer(layer))
                    })
                    .map_err(js_err)?;
                self.chart_config()?.active_layer()
            }
            _ => self
                .renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_active_layer(layer))
                .map_err(js_err)?,
        };
        self.sync_hitmap()?;
        to_js(&stored)
    }

    pub(crate) fn active_layer(&self) -> Result<JsValue, JsValue> {
        let layer = match self.c.monotonic {
            Some(_) => self.chart_config()?.active_layer(),
            None => self
                .renderer
                .chart(self.c.chart_id)
                .and_then(|chart| chart.active_layer())
                .map_err(js_err)?,
        };
        to_js(&layer)
    }

    // ---- pointer interaction (coordinates in canvas pixels) ----

    pub(crate) fn hit_test(&self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        let (display_config, _, _) = self.display_config()?;
        let series = self.chart_series()?;
        Ok(
            match self
                .c
                .view
                .hit_test_active_layer(&display_config, series, &self.c.hitmap, [x, y])
            {
                None => None,
                Some(LayerHit::Annotation { index, .. }) => {
                    Some(renderer::DecorationId::Annotation(index).element_id())
                }
                Some(LayerHit::Element(id)) => self.c.hitmap.get(id).map(|el| el.element_id()),
                Some(LayerHit::SizeLegend(part)) => Some(part.element_id().into()),
            },
        )
    }

    /// The selected rows of series `series_id` (#651), written straight
    /// into a new `Uint32Array`: the rows are counted, then read again
    /// into the array, so no wasm-side list is built.
    pub(crate) fn selected_rows(&self, series_id: &str) -> Result<js_sys::Uint32Array, JsValue> {
        let read = |fill: Option<&js_sys::Uint32Array>| -> Result<u32, JsValue> {
            let mut count = 0u32;
            let mut writer = fill.map(crate::borrowed_column::js_u32_writer);
            let mut visit = |row: u32| {
                if let Some(writer) = writer.as_mut() {
                    writer.push(row);
                }
                count += 1;
            };
            match self.c.monotonic {
                #[cfg(feature = "monotonic")]
                Some(id) => {
                    let chart = self.renderer.monotonic_chart_ref(id).map_err(js_err)?;
                    chart
                        .selected_rows(series_id)
                        .map_err(js_err)?
                        .for_each(&mut visit);
                }
                _ => {
                    let chart = self.renderer.chart(self.c.chart_id).map_err(js_err)?;
                    chart
                        .selected_rows(series_id)
                        .map_err(js_err)?
                        .for_each(&mut visit);
                }
            }
            if let Some(writer) = writer {
                writer.finish();
            }
            Ok(count)
        };
        let array = js_sys::Uint32Array::new_with_length(read(None)?);
        read(Some(&array))?;
        Ok(array)
    }

    pub(crate) fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
        let stepped = match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => self
                .renderer
                .monotonic_chart(id)
                .and_then(|mut chart| chart.step_selection(dx, dy)),
            _ => self
                .renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.step_selection(dx, dy)),
        };
        if !stepped.map_err(js_err)? {
            return Ok(false);
        }
        self.sync_hitmap()?;
        Ok(true)
    }

    pub(crate) fn zoom_view(&mut self, factor: f64) -> Result<bool, JsValue> {
        let mut cfg = self.chart_config()?.clone();
        if !cfg.zoom_view(factor) {
            return Ok(false);
        }
        self.replace_chart_config(cfg)?;
        Ok(true)
    }

    /// The preparation a pick of the shown chart at `at` needs (#722): the
    /// picker's pipelines and, with `data`, the typed data pick kernels a
    /// data pick dispatches, otherwise the nearest-datum kernels; compiled
    /// through the browser's async API by the job, so the pick compiles
    /// nothing on the page's thread (#299, #327, #381). A monotonic chart
    /// picks through its own query and needs only the picker. `None` when
    /// the pick needs nothing more.
    pub(crate) fn begin_pick_preparation(
        &mut self,
        at: [f32; 2],
        max_distance_px: f32,
        data: bool,
    ) -> Result<Option<renderer::PipelinePreparation>, JsValue> {
        if self.c.monotonic.is_some() {
            return Ok(self
                .renderer
                .begin_preparation(renderer::PreparationFeature::Picking));
        }
        let request = self.window_pick_request(at, max_distance_px)?;
        self.renderer
            .begin_pick_preparation(self.c.chart_id, request, data)
            .map_err(js_err)
    }

    /// The request of a window pick at `at`: the chart's document as the
    /// page draws it on its canvas ([`renderer::ChartRef::display_config`]).
    fn window_pick_request(
        &self,
        at: [f32; 2],
        max_distance_px: f32,
    ) -> Result<renderer::GpuPickRequest, JsValue> {
        let chart = self.renderer.chart(self.c.chart_id).map_err(js_err)?;
        let (placed, _, display_scale) = chart.display_config();
        Ok(renderer::GpuPickRequest::new(
            at,
            placed.document_area(),
            display_scale,
            max_distance_px,
        ))
    }

    /// The chart's picker cache, once the picker is enabled: what each pick
    /// prepares before it submits.
    pub(crate) fn prepare_chart_picking(&mut self) -> Result<(), JsValue> {
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => self
                .renderer
                .monotonic_chart(id)
                .map_err(js_err)?
                .prepare_picking()
                .map_err(js_err),
            _ => self
                .renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.prepare_picking())
                .map_err(js_err),
        }
    }

    /// A region selection in series `series` of the shown chart (#684),
    /// placed as the page draws the chart. A monotonic chart is refused.
    #[cfg(feature = "region_select")]
    pub(crate) fn region_ticket(
        &mut self,
        series: &str,
        region: renderer::SelectionRegion<'_>,
    ) -> Result<renderer::RegionSelectTicket, JsValue> {
        if self.c.monotonic.is_some() {
            return Err(web_error(
                "invalid_argument",
                "a monotonic chart is not region-selectable",
            ));
        }
        let placement = self.window_pick_request([0.0, 0.0], 0.0)?;
        self.renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| {
                chart.select_region(renderer::RegionSelectRequest::new(
                    series,
                    region,
                    placement.display_panel_px,
                    placement.display_scale,
                ))
            })
            .map_err(js_err)
    }

    /// Whether the shown chart draws from a stream: a monotonic chart
    /// never does (#271).
    pub(crate) fn shows_stream(&self) -> bool {
        self.c.monotonic.is_none() && self.renderer.is_streaming_chart(self.c.chart_id)
    }

    /// The request of a pick at canvas pixel `at` on a monotonic chart, as
    /// the window builds it for a general one: the document fitted to the
    /// surface.
    #[cfg(feature = "monotonic")]
    fn monotonic_pick_request(
        &self,
        id: renderer::MonotonicChartId,
        at: [f32; 2],
        max_distance_px: f32,
    ) -> Result<renderer::GpuPickRequest, JsValue> {
        let document = self
            .renderer
            .monotonic_chart_ref(id)
            .map(|chart| chart.config())
            .map_err(js_err)?
            .document_area();
        let (display_scale, display_panel_px) =
            renderer::fit_display_panel((document.width, document.height), self.c.surface_size);
        Ok(renderer::GpuPickRequest::new(
            at,
            display_panel_px,
            display_scale,
            max_distance_px,
        ))
    }

    /// A typed data pick on the shown chart.
    pub(crate) fn data_pick_ticket(
        &mut self,
        at: [f32; 2],
        max_distance_px: f32,
    ) -> Result<renderer::GpuDataPickTicket, JsValue> {
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => {
                let request = self.monotonic_pick_request(id, at, max_distance_px)?;
                self.renderer
                    .monotonic_chart(id)
                    .and_then(|mut chart| chart.pick_data(request))
                    .map_err(js_err)
            }
            _ => self
                .renderer
                .pick_window_data(self.c.chart_id, at, max_distance_px)
                .map_err(js_err),
        }
    }

    /// A point pick on a streamed chart, through the stream's view cache
    /// (rule 8): the page holds every other call while it runs.
    pub(crate) async fn pick_stream_point(
        &mut self,
        x: f32,
        y: f32,
        max_distance_px: f32,
    ) -> Result<JsValue, JsValue> {
        let Some(picked) = self
            .renderer
            .pick_chart_view_cache_at(self.c.chart_id, [x, y], max_distance_px)
            .await
            .map_err(js_err)?
        else {
            return Ok(JsValue::UNDEFINED);
        };
        let json = crate::picked_point_json_string(&picked).map_err(js_err)?;
        parse_text(&json)
    }

    /// Whether a point pick asks the typed data pick first: a drawn value
    /// label is a typed pick target the point pick does not see, and an
    /// energy-level (#203) or Feynman (#234) series is picked on the CPU
    /// through the same typed query.
    pub(crate) fn point_pick_asks_data(&self) -> Result<bool, JsValue> {
        Ok(self.chart_series()?.iter().any(|series| {
            series.is_dataless()
                || series
                    .value_label_text()
                    .is_some_and(|text| text.iter().any(|t| !t.is_empty()))
        }))
    }

    /// A point pick's answer from its typed data pick, if that pick hit a
    /// label or a DataLess element: the typed hit itself, not the selected
    /// element, so a label under the cursor answers even where a point
    /// series is drawn (#381). `None` hands the pick to the point query.
    pub(crate) fn point_pick_data_answer(
        &self,
        data: Option<renderer::PickedData>,
    ) -> Result<Option<JsValue>, JsValue> {
        match data {
            Some(renderer::PickedData::ValueLabel {
                source_id,
                series_id,
                category_index,
                part: None,
                distance_px,
            }) => {
                let json = crate::picked_label_json_string(
                    source_id.as_deref(),
                    &series_id,
                    category_index,
                    distance_px,
                )
                .map_err(js_err)?;
                parse_text(&json).map(Some)
            }
            // An energy-level hit is answered whole: its kind, row and (for
            // a label) part, for `press_energy_label`.
            Some(picked) if self.is_dataless_series(picked.series_id())? => {
                let json = crate::picked_data_json_string(&picked).map_err(js_err)?;
                parse_text(&json).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// The point pick of the shown chart at `at`.
    pub(crate) fn point_pick_ticket(
        &mut self,
        at: [f32; 2],
        max_distance_px: f32,
    ) -> Result<renderer::GpuPickTicket, JsValue> {
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => {
                let request = self.monotonic_pick_request(id, at, max_distance_px)?;
                self.renderer
                    .monotonic_chart(id)
                    .map_err(js_err)?
                    .pick(request)
                    .map_err(js_err)
            }
            _ => self
                .renderer
                .pick_window_point(self.c.chart_id, at, max_distance_px)
                .map_err(js_err),
        }
    }

    pub(crate) fn press_value_label(&mut self, label_id: &str) -> Result<bool, JsValue> {
        let Some((series_id, index)) = renderer::data_config::parse_value_label_id(label_id) else {
            return Ok(false);
        };
        let Some(series) = self
            .chart_series()?
            .iter()
            .find(|series| series.series_id == series_id)
        else {
            return Ok(false);
        };
        if !series
            .value_label_text()
            .is_some_and(|text| index < text.len())
        {
            return Ok(false);
        }
        let reference = renderer::config::PickedDataRef::ValueLabel {
            source_id: series.source_id.clone(),
            series_id: series.series_id.clone(),
            category_index: index,
            part: None,
        };
        if self.chart_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(None);
        let mut config = self.chart_config()?.clone();
        let mut picked = config.picked_data.take().unwrap_or_default();
        picked.refs = vec![reference];
        config.picked_data = Some(picked);
        self.replace_chart_config(config)?;
        self.c.annotation_pointer = false;
        self.c.resizing = None;
        self.c.dragging = true;
        self.c.value_label_pointer = true;
        Ok(true)
    }

    pub(crate) fn press_range_link(
        &mut self,
        series_id: &str,
        index: usize,
        extent_px: Option<f32>,
    ) -> Result<bool, JsValue> {
        let Some(series) = self
            .chart_series()?
            .iter()
            .find(|series| series.series_id == series_id)
        else {
            return Ok(false);
        };
        if !series
            .render_type
            .range_links()
            .is_some_and(|links| index < links.links.len())
        {
            return Ok(false);
        }
        let reference = renderer::config::PickedDataRef::HistogramBin {
            source_id: series.source_id.clone(),
            series_id: series.series_id.clone(),
            bin_index: index,
            half: None,
        };
        if self.chart_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(None);
        let mut config = self.chart_config()?.clone();
        let mut picked = config.picked_data.take().unwrap_or_default();
        picked.refs = vec![reference];
        config.picked_data = Some(picked);
        self.replace_chart_config(config)?;
        self.c.link_exit_limit = match extent_px.filter(|e| e.is_finite() && *e > 0.0) {
            Some(extent) => Some(self.display_delta_to_document(extent, 0.0)?.0),
            None => None,
        };
        self.c.annotation_pointer = false;
        self.c.resizing = None;
        self.c.dragging = true;
        self.c.value_label_pointer = true;
        Ok(true)
    }

    pub(crate) fn set_link_exit_offset(
        &mut self,
        series_id: &str,
        index: usize,
        offset: Option<f32>,
    ) -> Result<bool, JsValue> {
        let mut series = self.chart_series()?.to_vec();
        let Some(links) = series
            .iter_mut()
            .find(|s| s.series_id == series_id)
            .and_then(|s| s.render_type.range_links_mut())
        else {
            return Ok(false);
        };
        if !links.set_link_exit_offset(index, offset) {
            return Ok(false);
        }
        let config = self.chart_config()?.clone();
        self.replace_chart_state(config, series)?;
        Ok(true)
    }

    /// Whether `series_id` names a DataLess series of the chart: an
    /// energy-level series or a Feynman diagram.
    fn is_dataless_series(&self, series_id: &str) -> Result<bool, JsValue> {
        Ok(self
            .chart_series()?
            .iter()
            .any(|s| s.series_id == series_id && s.is_dataless()))
    }

    pub(crate) fn press_feynman(
        &mut self,
        series_id: &str,
        kind: &str,
        index: usize,
        part: Option<String>,
    ) -> Result<bool, JsValue> {
        use renderer::config::PickedDataRef;
        use renderer::{FeynmanHit, FeynmanLabelPart};
        let Some(series) = self
            .chart_series()?
            .iter()
            .find(|series| series.series_id == series_id)
        else {
            return Ok(false);
        };
        let Some(diagram) = series.render_type.feynman() else {
            return Ok(false);
        };
        let (source_id, series_id) = (series.source_id.clone(), series.series_id.clone());
        let (drag, reference) = match kind {
            "feynman_vertex" if index < diagram.vertices.len() => (
                FeynmanHit::Vertex(index),
                PickedDataRef::FeynmanVertex {
                    source_id,
                    series_id: series_id.clone(),
                    vertex_index: index,
                },
            ),
            "feynman_propagator" if index < diagram.propagators.len() => (
                FeynmanHit::Propagator(index),
                PickedDataRef::FeynmanPropagator {
                    source_id,
                    series_id: series_id.clone(),
                    propagator_index: index,
                },
            ),
            "feynman_label" => {
                let part = match part.as_deref() {
                    Some("vertex") => FeynmanLabelPart::Vertex,
                    Some("propagator") => FeynmanLabelPart::Propagator,
                    Some("momentum") => FeynmanLabelPart::Momentum,
                    _ => return Ok(false),
                };
                if diagram.label_offset(part, index).is_none() {
                    return Ok(false);
                }
                (
                    FeynmanHit::Label(part, index),
                    PickedDataRef::FeynmanLabel {
                        source_id,
                        series_id: series_id.clone(),
                        part,
                        index,
                    },
                )
            }
            _ => return Ok(false),
        };
        if self.chart_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(None);
        let mut config = self.chart_config()?.clone();
        let mut picked = config.picked_data.take().unwrap_or_default();
        picked.refs = vec![reference];
        config.picked_data = Some(picked);
        self.replace_chart_config(config)?;
        self.c.annotation_pointer = false;
        self.c.resizing = None;
        self.c.dragging = true;
        // A label moves through the value-label drag (`move_value_label`);
        // a vertex or a line through the panel's axes.
        if let FeynmanHit::Label(..) = drag {
            self.c.value_label_pointer = true;
            self.c.feynman_pointer = None;
        } else {
            self.c.value_label_pointer = false;
            self.c.feynman_pointer = Some((series_id, drag));
        }
        Ok(true)
    }

    pub(crate) fn place_feynman_vertices(&mut self, series_id: &str) -> Result<bool, JsValue> {
        let laid_out = self
            .renderer
            .chart_mut(self.c.chart_id)
            .and_then(|mut chart| chart.place_feynman_vertices(series_id))
            .map_err(js_err)?;
        if laid_out {
            self.request_host_redraw();
        }
        Ok(laid_out)
    }

    pub(crate) fn press_energy_label(
        &mut self,
        series_id: &str,
        part: &str,
        index: usize,
    ) -> Result<bool, JsValue> {
        use renderer::LabelPart;
        let part = match part {
            "level" => LabelPart::Level,
            "transition" => LabelPart::Transition,
            "limit" => LabelPart::Limit,
            "band" => LabelPart::Band,
            _ => return Ok(false),
        };
        let Some(series) = self
            .chart_series()?
            .iter()
            .find(|series| series.series_id == series_id)
        else {
            return Ok(false);
        };
        let Some(levels) = series.render_type.energy_levels() else {
            return Ok(false);
        };
        if levels.label_offset(part, index).is_none() {
            return Ok(false);
        }
        let reference = renderer::config::PickedDataRef::ValueLabel {
            source_id: series.source_id.clone(),
            series_id: series.series_id.clone(),
            category_index: index,
            part: Some(part),
        };
        if self.chart_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(None);
        let mut config = self.chart_config()?.clone();
        let mut picked = config.picked_data.take().unwrap_or_default();
        picked.refs = vec![reference];
        config.picked_data = Some(picked);
        self.replace_chart_config(config)?;
        self.c.annotation_pointer = false;
        self.c.resizing = None;
        self.c.dragging = true;
        self.c.value_label_pointer = true;
        Ok(true)
    }

    /// `onMove` of a drag `pressValueLabel` or `pressEnergyLabel`
    /// started: the selected label moves by the delta in document pixels.
    fn move_value_label(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        // A Feynman label moves its row's own offset (#234).
        if let Some(renderer::config::PickedDataRef::FeynmanLabel {
            series_id,
            part,
            index,
            ..
        }) = self
            .chart_config()?
            .picked_data
            .as_ref()
            .and_then(|picked| picked.refs.first())
            .cloned()
        {
            let (dx, dy) = self.display_delta_to_document(dx, dy)?;
            let mut series = self.chart_series()?.to_vec();
            let Some(diagram) = series
                .iter_mut()
                .find(|s| s.series_id == series_id)
                .and_then(|s| s.render_type.feynman_mut())
            else {
                return Ok(());
            };
            if diagram.drag_label(part, index, dx, dy) == NudgeResult::Moved {
                let config = self.chart_config()?.clone();
                self.replace_chart_state(config, series)?;
            }
            return Ok(());
        }
        // A dependency link moves its exit along its predecessor (#357):
        // along the value axis as it runs on screen (`range_link_drag_along`).
        if let Some(renderer::config::PickedDataRef::HistogramBin {
            series_id,
            bin_index,
            ..
        }) = self
            .chart_config()?
            .picked_data
            .as_ref()
            .and_then(|picked| picked.refs.first())
            .cloned()
            && self
                .chart_series()?
                .iter()
                .any(|s| s.series_id == series_id && s.render_type.range_links().is_some())
        {
            let (dx, dy) = self.display_delta_to_document(dx, dy)?;
            let along = crate::range_link_drag_along(self.chart_config()?, &series_id, dx, dy);
            let mut series = self.chart_series()?.to_vec();
            if let Some(links) = series
                .iter_mut()
                .find(|s| s.series_id == series_id)
                .and_then(|s| s.render_type.range_links_mut())
                && links.drag_link_exit(bin_index, along, self.c.link_exit_limit)
                    == NudgeResult::Moved
            {
                self.replace_chart_series(series)?;
            }
            return Ok(());
        }
        let Some(renderer::config::PickedDataRef::ValueLabel {
            series_id,
            category_index,
            part,
            ..
        }) = self
            .chart_config()?
            .picked_data
            .as_ref()
            .and_then(|picked| picked.refs.first())
            .cloned()
        else {
            return Ok(());
        };
        let (dx, dy) = self.display_delta_to_document(dx, dy)?;
        let mut series = self.chart_series()?.to_vec();
        let Some(item) = series.iter_mut().find(|s| s.series_id == series_id) else {
            return Ok(());
        };
        // An energy-level label moves its row's own offset (#203).
        if let (Some(part), Some(levels)) = (part, item.render_type.energy_levels_mut()) {
            if levels.drag_label(part, category_index, dx, dy) == NudgeResult::Moved {
                self.replace_chart_series(series)?;
            }
            return Ok(());
        }
        let count = item.value_label_text().map_or(0, <[String]>::len);
        if item.drag_value_label(category_index, count, dx, dy) == NudgeResult::Moved {
            self.replace_chart_series(series)?;
        }
        Ok(())
    }

    pub(crate) fn next_view_point_index(
        &self,
        source_id: Option<String>,
        series_id: String,
        current: f64,
        forward: bool,
    ) -> Result<JsValue, JsValue> {
        let current = js_safe_u64(current, "current point index")?;
        let current = usize::try_from(current)
            .map_err(|_| web_error("out_of_range", "point index exceeds platform size"))?;
        Ok(self
            .renderer
            .next_view_point_index(
                self.c.chart_id,
                source_id.as_deref(),
                &series_id,
                current,
                if forward {
                    renderer::StepDirection::Forward
                } else {
                    renderer::StepDirection::Backward
                },
            )
            .map_or(JsValue::UNDEFINED, |index| JsValue::from_f64(index as f64)))
    }

    /// A data pick on a streamed chart: its point, through the stream's
    /// view cache (rule 8).
    pub(crate) async fn pick_stream_data(
        &mut self,
        x: f32,
        y: f32,
        max_distance_px: f32,
    ) -> Result<JsValue, JsValue> {
        let Some(picked) = self
            .renderer
            .pick_chart_view_cache_at(self.c.chart_id, [x, y], max_distance_px)
            .await
            .map_err(js_err)?
        else {
            return Ok(JsValue::UNDEFINED);
        };
        let tagged = renderer::PickedData::Point {
            source_id: picked.source_id,
            series_id: picked.series_id,
            point_index: picked.point_index,
            distance_px: picked.distance_px,
        };
        let json = crate::picked_data_json_string(&tagged).map_err(js_err)?;
        parse_text(&json)
    }

    pub(crate) fn set_picked_data(&mut self, picked: JsValue) -> Result<(), JsValue> {
        let picked = crate::picked_data_from_json(&json_text(&picked, "picked")?)
            .map_err(|error| web_error("json", error))?;
        let mut config = self.chart_config()?.clone();
        config.picked_data = picked;
        self.replace_chart_config(config)
    }

    pub(crate) fn on_press(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        self.c.value_label_pointer = false;
        // A Feynman part drag ends with its press: a release that never
        // came does not carry it into this gesture.
        self.c.feynman_pointer = None;
        self.c.plot_resize = None;
        // Borrow the renderer field alone, so the pointer state below stays
        // assignable while the placed config is in use. The series are
        // borrowed for the size legend (#798).
        let ((display_config, _, _), series) = match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => self
                .renderer
                .monotonic_chart_ref(id)
                .map(|chart| (chart.display_config(), chart.series())),
            _ => self
                .renderer
                .chart(self.c.chart_id)
                .map(|chart| (chart.display_config(), chart.series())),
        }
        .map_err(js_err)?;
        let routes_annotations = renderer::AnnotationMap::receives_pointer(
            display_config.active_layer(),
            &display_config.annotations,
        );
        if routes_annotations
            && let Some(index) = self.c.selected_annotation
            && let Ok(id) = self.annotation_hit_id(index)
            && let Some(handle) = self.c.view.annotation_map().hit_resize_handle(id, [x, y])
        {
            self.c.resizing = Some(handle);
            self.c.dragging = false;
            self.c.annotation_pointer = true;
            return Ok(true);
        }
        let routed =
            self.c
                .view
                .hit_test_active_layer(&display_config, series, &self.c.hitmap, [x, y]);
        if let Some(LayerHit::Annotation { index, .. }) = routed {
            if self.chart_selection()?.is_some() || self.chart_size_legend_selection()?.is_some() {
                self.set_chart_selection(None)?;
            }
            self.set_selected_annotation(Some(index));
            self.c.resizing = None;
            self.c.dragging = true;
            self.c.annotation_pointer = true;
            // The annotation map's frame is the display's canvas pixels.
            self.c.drag_snap = self.new_drag_snap(1.0)?;
            return Ok(true);
        }
        self.c.annotation_pointer = false;
        let selected = self.chart_selection()?;
        // Resize handles on the selected element win over hit-testing.
        if let Some(id) = selected
            && let Some(rz) = self.c.hitmap.get(id).and_then(|el| el.as_resizable())
            && let Some(handle) = rz.hit_resize_handle(
                &display_config,
                &CpuTextMeasure::for_style(&display_config.draw_style),
                x,
                y,
            )
        {
            self.c.resizing = Some(handle);
            self.c.dragging = false;
            self.c.drag_pointer = self.display_point_to_document(x, y)?;
            let (horizontal, vertical) = rz.resize_targets(handle);
            if moves_subplot_frame(horizontal.as_ref()) || moves_subplot_frame(vertical.as_ref()) {
                self.hold_display()?;
            }
            return Ok(true);
        }

        // The size legend lies above the chart's own elements (#798): it
        // is selected and dragged as a whole, without snapping.
        if let Some(LayerHit::SizeLegend(part)) = routed {
            if self.chart_size_legend_selection()? != Some(part) {
                self.set_chart_size_legend_selection(Some(part))?;
            }
            self.set_selected_annotation(None);
            self.c.resizing = None;
            self.c.dragging = true;
            self.c.drag_snap = renderer::layout::DragSnap::off();
            return Ok(true);
        }
        // A parent that only holds subplots is hit as a bare frame (#1062).
        let new_sel = self.c.hitmap.hit_test_drawn(
            &display_config,
            series.iter().map(|series| series.series_id.as_str()),
            &CpuTextMeasure::for_style(&display_config.draw_style),
            x,
            y,
        );
        let dragging = new_sel.is_some_and(|id| {
            self.c
                .hitmap
                .get(id)
                .is_some_and(|el| el.as_draggable().is_some())
        });
        if new_sel != selected || self.chart_size_legend_selection()?.is_some() {
            self.set_chart_selection(new_sel)?;
        }
        if new_sel.is_some() || routes_annotations {
            self.set_selected_annotation(None);
        }
        self.c.resizing = None;
        self.c.dragging = dragging;
        self.c.drag_pointer = self.display_point_to_document(x, y)?;
        // Decorations drag in document pixels, the display shows them at
        // its scale: the reach is the same on screen at every zoom (#440).
        let (scale, _) = self.display_scale_and_panel()?;
        self.c.drag_snap = self.new_drag_snap(scale)?;
        let frame = new_sel
            .and_then(|id| self.c.hitmap.get(id))
            .and_then(|el| el.as_draggable())
            .map(|drag| drag.nudge_element());
        if moves_subplot_frame(frame.as_ref()) {
            self.hold_display()?;
        }
        Ok(new_sel.is_some())
    }

    pub(crate) fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        if let Some((series_id, drag)) = &self.c.feynman_pointer {
            if self.c.dragging && dx.is_finite() && dy.is_finite() {
                let (dx, dy) = self.display_delta_to_document(dx, dy)?;
                let moved = self
                    .renderer
                    .chart_mut(self.c.chart_id)
                    .and_then(|mut chart| chart.drag_feynman(series_id, *drag, dx, dy))
                    .map_err(js_err)?;
                if moved == NudgeResult::Moved {
                    self.request_host_redraw();
                }
            }
            return Ok(());
        }
        if self.c.value_label_pointer {
            if self.c.dragging && dx.is_finite() && dy.is_finite() {
                self.move_value_label(dx, dy)?;
            }
            return Ok(());
        }
        if self.c.annotation_pointer {
            if let Some(index) = self.c.selected_annotation
                && (self.c.dragging || self.c.resizing.is_some())
                && dx.is_finite()
                && dy.is_finite()
            {
                self.move_annotation(index, dx, dy, self.c.resizing)?;
            }
            return Ok(());
        }
        if let Some(part) = self.chart_size_legend_selection()? {
            if self.c.dragging && dx.is_finite() && dy.is_finite() {
                self.move_size_legend(part, dx, dy)?;
            }
            return Ok(());
        }
        let Some(id) = self.chart_selection()? else {
            return Ok(());
        };
        let (dx, dy) = self.display_delta_to_document(dx, dy)?;
        // Containment is measured on the drawn parts, with the font the
        // document draws with. The document is copied only by a gesture
        // that edits it.
        let measure = CpuTextMeasure::for_style(&self.chart_config()?.draw_style);
        if let Some(handle) = self.c.resizing {
            let at = self.c.drag_pointer;
            self.c.drag_pointer = [at[0] + dx, at[1] + dy];
            let Some(rz) = self.c.hitmap.get(id).and_then(|el| el.as_resizable()) else {
                return Ok(());
            };
            let plot_edge = |edge: &Option<renderer::layout::Element>| {
                matches!(edge, Some(renderer::layout::Element::DataAreaEdge(_)))
            };
            let (horizontal, vertical) = rz.resize_targets(handle);
            if (plot_edge(&horizontal) || plot_edge(&vertical)) && self.has_monotonic()? {
                // A plot-area resize of a monotonic chart is a resize, which
                // takes the groups' sources (#271): the gesture proposes the
                // plot rect and the host applies it on release
                // (`take_plot_resize_request`, `resize_monotonic`).
                let mut proposed = match self.c.plot_resize.take() {
                    Some(proposed) => proposed,
                    None => self.chart_config()?.clone(),
                };
                let _ = rz.resize_from(&mut proposed, &measure, handle, at, dx, dy);
                self.c.plot_resize = Some(proposed);
            } else {
                let mut config = self.chart_config()?.clone();
                if rz.resize_from(&mut config, &measure, handle, at, dx, dy) == NudgeResult::Moved {
                    self.drag_chart_config(config)?;
                }
            }
            return Ok(());
        }
        if self.c.dragging
            && self
                .c
                .hitmap
                .get(id)
                .is_some_and(|el| el.as_draggable().is_some())
        {
            let at = self.c.drag_pointer;
            self.c.drag_pointer = [at[0] + dx, at[1] + dy];
            let mut config = self.chart_config()?.clone();
            // The move snaps to guides (#440) and goes through the
            // element's own drag policy, as before.
            let areas = config.snap_areas();
            let moved = self.c.hitmap.drag_snapped(
                id,
                &mut config,
                &measure,
                Some(at),
                dx,
                dy,
                areas,
                &mut self.c.drag_snap,
            );
            if moved == Some(NudgeResult::Moved) {
                self.drag_chart_config(config)?;
            }
            self.show_snap_guides(self.c.drag_snap.guides())?;
        }
        Ok(())
    }

    /// Move `part` of the size legend by a display delta (#798): the
    /// document moves through [`renderer::Config::nudge_size_legend`],
    /// which reads the series the legend explains.
    fn move_size_legend(
        &mut self,
        part: renderer::size_legend::SizeLegendRef,
        dx: f32,
        dy: f32,
    ) -> Result<(), JsValue> {
        let (dx, dy) = self.display_delta_to_document(dx, dy)?;
        let mut config = self.chart_config()?.clone();
        let measure = CpuTextMeasure::for_style(&config.draw_style);
        let moved = config.nudge_size_legend(part, self.chart_series()?, &measure, dx, dy);
        if moved == NudgeResult::Moved {
            self.drag_chart_config(config)?;
        }
        Ok(())
    }

    pub(crate) fn set_snap_modifier(&mut self, held: bool) -> Result<(), JsValue> {
        if self.c.snap_modifier == held {
            return Ok(());
        }
        self.c.snap_modifier = held;
        let enabled = !held && self.chart_config()?.snaps_while_dragging();
        self.c.drag_snap.set_enabled(enabled);
        if !enabled {
            self.show_snap_guides(renderer::layout::SnapGuides::NONE)?;
            self.show_annotation_guides(renderer::layout::SnapGuides::NONE);
        }
        Ok(())
    }

    /// The snap state of a new drag: snapping within the reach on screen
    /// for a frame shown at `display_scale`, off when the document turns
    /// snapping off (`snap_to_guides: false`) or the modifier is held.
    fn new_drag_snap(&self, display_scale: f32) -> Result<renderer::layout::DragSnap, JsValue> {
        Ok(
            if self.c.snap_modifier || !self.chart_config()?.snaps_while_dragging() {
                renderer::layout::DragSnap::off()
            } else {
                renderer::layout::DragSnap::new(display_scale)
            },
        )
    }

    /// Show `guides` with the chart element's selection box (#440).
    fn show_snap_guides(&mut self, guides: renderer::layout::SnapGuides) -> Result<(), JsValue> {
        match self.c.monotonic {
            #[cfg(feature = "monotonic")]
            Some(id) => self
                .renderer
                .monotonic_chart(id)
                .and_then(|mut chart| chart.set_snap_guides(guides)),
            _ => self
                .renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.set_snap_guides(guides)),
        }
        .map_err(js_err)
    }

    /// Show `guides` with the selected annotation's box (#440): the next
    /// frame redraws the annotation overlay.
    pub(crate) fn show_annotation_guides(&mut self, guides: renderer::layout::SnapGuides) {
        if self.c.annotation_guides != guides {
            self.c.annotation_guides = guides;
            self.c.annotation_selection_dirty = true;
            self.c.redraw_pending = true;
        }
    }

    pub(crate) fn on_release(&mut self) -> Result<(), JsValue> {
        if let Some(proposed) = self.c.plot_resize.take() {
            let current = self.chart_config()?.data_area().ok().map(|area| area.0);
            self.c.plot_resize_request = proposed
                .data_area()
                .ok()
                .map(|area| area.0)
                .filter(|&area| Some(area) != current);
        }
        self.c.dragging = false;
        self.c.resizing = None;
        self.c.annotation_pointer = false;
        self.c.value_label_pointer = false;
        self.c.feynman_pointer = None;
        // The guides go with the drag (#440).
        self.c.drag_snap.release();
        self.show_snap_guides(renderer::layout::SnapGuides::NONE)?;
        self.show_annotation_guides(renderer::layout::SnapGuides::NONE);
        if self.c.display_held {
            self.c.display_held = false;
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.hold_display(renderer::DisplayHold::Released))
                .map_err(js_err)?;
        }
        Ok(())
    }

    /// Applies the config a drag moved. On a monotonic chart (#271) a move
    /// that would move its x-to-pixel mapping (a frame drag that changes the
    /// document's size, say) is refused by its document editor, and the
    /// drag keeps the chart as it is; a plot-area resize is proposed to the
    /// host instead (`takePlotResizeRequest`). Every other drag applies
    /// as on any chart.
    fn drag_chart_config(&mut self, config: renderer::Config) -> Result<(), JsValue> {
        let Some(id) = self.c.monotonic else {
            return self.replace_chart_config(config);
        };
        #[cfg(not(feature = "monotonic"))]
        match id {}
        #[cfg(feature = "monotonic")]
        match self
            .renderer
            .monotonic_chart(id)
            .and_then(|mut chart| chart.edit_config(|editor| editor.assign(config)))
            .map_err(js_err)?
        {
            Ok(()) => self.sync_hitmap(),
            // The drag would move the mapping: the chart stays as it is.
            Err(_) => Ok(()),
        }
    }

    /// Hold the display placement while a subplot frame drags (#205). A
    /// chart with monotonic series is never held (#271): the release would
    /// fit the document to the canvas again and move a series' mapping
    /// without its source.
    fn hold_display(&mut self) -> Result<(), JsValue> {
        if !self.c.display_held && !self.has_monotonic()? {
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.hold_display(renderer::DisplayHold::Held))
                .map_err(js_err)?;
            self.c.display_held = true;
        }
        Ok(())
    }

    pub(crate) fn clear_selection(&mut self) -> Result<(), JsValue> {
        if self.chart_selection()?.is_some() || self.chart_size_legend_selection()?.is_some() {
            self.set_chart_selection(None)?;
        }
        self.set_selected_annotation(None);
        self.c.dragging = false;
        self.c.resizing = None;
        self.c.annotation_pointer = false;
        self.c.value_label_pointer = false;
        self.c.feynman_pointer = None;
        self.c.plot_resize = None;
        self.c.drag_snap.release();
        self.show_snap_guides(renderer::layout::SnapGuides::NONE)?;
        self.show_annotation_guides(renderer::layout::SnapGuides::NONE);
        if self.c.display_held {
            self.c.display_held = false;
            self.renderer
                .chart_mut(self.c.chart_id)
                .and_then(|mut chart| chart.hold_display(renderer::DisplayHold::Released))
                .map_err(js_err)?;
        }
        self.request_host_redraw();
        Ok(())
    }

    pub(crate) fn has_selection(&self) -> Result<bool, JsValue> {
        Ok(self.chart_selection()?.is_some()
            || self.chart_size_legend_selection()?.is_some()
            || self.c.selected_annotation.is_some())
    }
}

/// Whether a drag or handle target moves a subplot's frame (#205).
fn moves_subplot_frame(element: Option<&renderer::layout::Element>) -> bool {
    matches!(
        element,
        Some(
            renderer::layout::Element::SubplotFrame(_)
                | renderer::layout::Element::SubplotFrameEdge(..)
        )
    )
}

impl ChartCtx<'_> {
    /// The records the energy-level `series` draws, its own or its
    /// source's among the chart's series (`renderer::energy_level_records`).
    fn energy_records<'s>(
        &'s self,
        series: &'s renderer::SeriesConfig,
    ) -> Result<&'s renderer::EnergyLevelSeries, JsValue> {
        let levels = series.render_type.energy_levels().ok_or_else(|| {
            web_error(
                "wrong_kind",
                "selected series is not an energy-level diagram",
            )
        })?;
        renderer::energy_level_records(levels, self.chart_series()?).ok_or_else(|| {
            web_error(
                "wrong_kind",
                "the energy-level source names no series with records",
            )
        })
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait PickingPage {
    fn web_read_selection_samples(
        &self,
        known: &mut SelectionReads,
        samples: &[(String, usize)],
    ) -> Result<Vec<f64>, JsValue>;
    fn web_read_selection_lanes<T>(
        &self,
        known: &mut SelectionReads,
        samples: &[(String, usize)],
        decode: fn([u8; 8]) -> T,
    ) -> Result<Vec<T>, JsValue>;
    fn web_read_handle_samples(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
    ) -> Result<Vec<f64>, JsValue>;
    fn web_read_handle_indices(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
    ) -> Result<Vec<u32>, JsValue>;
    fn web_read_handle_lanes<T>(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
        decode: fn([u8; 8]) -> T,
    ) -> Result<Vec<T>, JsValue>;
}

impl PickingPage for WindowedRenderer<'static> {
    fn web_read_selection_samples(
        &self,
        known: &mut SelectionReads,
        samples: &[(String, usize)],
    ) -> Result<Vec<f64>, JsValue> {
        self.web_read_selection_lanes(known, samples, |[h0, h1, h2, h3, l0, l1, l2, l3]| {
            f32::from_le_bytes([h0, h1, h2, h3]) as f64
                + f32::from_le_bytes([l0, l1, l2, l3]) as f64
        })
    }

    fn web_read_selection_lanes<T>(
        &self,
        known: &mut SelectionReads,
        samples: &[(String, usize)],
        decode: fn([u8; 8]) -> T,
    ) -> Result<Vec<T>, JsValue> {
        let reads = samples
            .iter()
            .map(|(column, index)| {
                let handle = self
                    .pool()
                    .handle_for(column)
                    .ok_or_else(|| web_error("stale", "selected column no longer exists"))?;
                Ok((handle, *index))
            })
            .collect::<Result<Vec<_>, JsValue>>()?;
        self.web_read_handle_lanes(known, &reads, decode)
    }

    fn web_read_handle_samples(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
    ) -> Result<Vec<f64>, JsValue> {
        self.web_read_handle_lanes(known, reads, |[h0, h1, h2, h3, l0, l1, l2, l3]| {
            f32::from_le_bytes([h0, h1, h2, h3]) as f64
                + f32::from_le_bytes([l0, l1, l2, l3]) as f64
        })
    }

    fn web_read_handle_indices(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
    ) -> Result<Vec<u32>, JsValue> {
        self.web_read_handle_lanes(known, reads, |[i0, i1, i2, i3, ..]| {
            u32::from_le_bytes([i0, i1, i2, i3])
        })
    }

    fn web_read_handle_lanes<T>(
        &self,
        known: &mut SelectionReads,
        reads: &[(renderer::ColumnHandle, usize)],
        decode: fn([u8; 8]) -> T,
    ) -> Result<Vec<T>, JsValue> {
        if reads
            .iter()
            .any(|(handle, index)| *index >= handle.len_values())
        {
            return Err(web_error("stale", "selected index is outside the column"));
        }
        known.lanes(reads, decode)
    }
}

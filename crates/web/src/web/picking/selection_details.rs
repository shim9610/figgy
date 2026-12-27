//! `FiggyChart::selection_details`: the first typed selection as an object,
//! one method per picked family.

use super::*;

impl ChartCtx<'_> {
    pub(crate) fn selection_details(&self, known: &mut SelectionReads) -> Result<JsValue, JsValue> {
        use renderer::config::PickedDataRef;
        let Some(reference) = self
            .chart_config()?
            .picked_data
            .as_ref()
            .and_then(|selection| selection.refs.first())
            .cloned()
        else {
            return Ok(JsValue::NULL);
        };
        let series = self
            .chart_series()?
            .iter()
            .find(|series| series.series_id == reference.series_id())
            .cloned()
            .ok_or_else(|| web_error("stale", "selected series no longer exists"))?;
        let mut result = serde_json::json!({"identity": reference, "series_id": series.series_id});
        match &reference {
            // An energy-level series is DataLess (#321): its pick names a
            // row of its records, a histogram bin a level stroke and a point
            // a transition. The row is reported as configured; no column is
            // read and no histogram path is taken.
            PickedDataRef::HistogramBin { bin_index, .. }
                if series.render_type.energy_levels().is_some() =>
            {
                self.energy_level_details(&series, bin_index, &mut result)?;
            }
            PickedDataRef::Point { point_index, .. }
                if series.render_type.energy_levels().is_some() =>
            {
                self.energy_transition_details(&series, point_index, &mut result)?;
            }
            // A monotonic series' point is a kept point of its envelope
            // (#271): its x and y are read from the envelope, not the GPU.
            #[cfg(feature = "monotonic")]
            PickedDataRef::Point { point_index, .. } if series.monotonic().is_some() => {
                self.monotonic_point_details(&series, point_index, &mut result)?;
            }
            // A box plot's raw point reports its category (its position
            // column's value there, and the category it names) and its
            // value, read back from the GPU columns the draw used.
            PickedDataRef::Point { point_index, .. }
                if series
                    .render_type
                    .box_plot()
                    .is_some_and(|b| b.points.is_some()) =>
            {
                self.box_point_details(known, &series, point_index, &mut result)?;
            }
            // A tree node (#646) reports its row and, when the series names
            // one, its distance (from the root, or its merge height), read
            // back from the GPU column the draw used. Its parent is the
            // host's own upload; nothing the renderer laid out is reported.
            PickedDataRef::Point { point_index, .. } if series.render_type.tree().is_some() => {
                self.tree_node_details(known, &series, point_index, &mut result)?;
            }
            // A tile matrix entry (#648) reports its cell, its glyph and the
            // values its colour and size came from, read back from the GPU
            // columns the draw used.
            #[cfg(feature = "tile_matrix")]
            PickedDataRef::Point { point_index, .. }
                if series.render_type.tile_matrix().is_some() =>
            {
                self.tile_matrix_details(known, &series, point_index, &mut result)?;
            }
            PickedDataRef::Point { point_index, .. } => {
                self.point_details(known, series, point_index, &mut result)?;
            }
            // A box reports its category (on a numeric axis, its position)
            // and its statistics, read back from the record's GPU columns
            // the draw used.
            PickedDataRef::HistogramBin {
                bin_index, half, ..
            } if series.render_type.box_plot().is_some() => {
                self.box_details(known, &series, bin_index, half, &mut result)?;
            }
            // A range bar reports the values its columns hold for its row,
            // read back from the GPU columns the draw used: its position
            // (and, on a categorical axis, the category there), end, start
            // and, when the series has them, its low and high, total flag
            // or state, and progress. Never a difference or a duration:
            // those are the host's to derive.
            PickedDataRef::HistogramBin { bin_index, .. }
                if series.render_type.range_bars().is_some() =>
            {
                self.range_bar_details(known, &series, bin_index, &mut result)?;
            }
            // A dependency link (#357) reports its index, the two rows it
            // joins and its exit offset, from its SSOT entry.
            PickedDataRef::HistogramBin { bin_index, .. }
                if series.render_type.range_links().is_some() =>
            {
                let link = series
                    .render_type
                    .range_links()
                    .and_then(|links| links.links.get(*bin_index));
                result["index"] = serde_json::json!(bin_index);
                result["from"] = serde_json::json!(link.map(|l| l.from));
                result["to"] = serde_json::json!(link.map(|l| l.to));
                result["exit_fraction"] = serde_json::json!(link.and_then(|l| l.exit_fraction));
            }
            // A ribbon (#649) reports the values its columns hold for its
            // link, read back from the GPU columns the draw used: each end's
            // start, end, segment and lane, its weight and its mapped
            // colour and size values. Never a flow total: that is the
            // host's to derive. A flow series (#678) reports its link's
            // nodes and weight, or its node's name and the totals the
            // renderer laid it out from.
            #[cfg(feature = "ribbon")]
            PickedDataRef::HistogramBin { bin_index, .. }
                if series.render_type.ribbon().is_some() =>
            {
                self.ribbon_details(known, &series, bin_index, &mut result)?;
            }
            // A category bar reports its category and its value, read back
            // from the GPU column the draw used.
            PickedDataRef::HistogramBin { bin_index, .. }
                if series.render_type.category_bars().is_some() =>
            {
                self.category_bar_details(known, &series, bin_index, &mut result)?;
            }
            PickedDataRef::HistogramBin { bin_index, .. } => {
                self.renderer
                    .web_histogram_bin_details(known, &series, bin_index, &mut result)?;
            }
            PickedDataRef::MatrixCell {
                x_index, y_index, ..
            } => {
                self.renderer.web_matrix_cell_details(
                    known,
                    &series,
                    x_index,
                    y_index,
                    &mut result,
                )?;
            }
            // A value label reports its category, its drawn string and its
            // drag offset: configuration, nothing is read back.
            // An energy-level label (#318) lives in the series' own rows:
            // `part` names the list, `category_index` the row. It reports
            // the row's id, its label and drag offset, all configuration;
            // the categorical label text is never looked up.
            PickedDataRef::ValueLabel {
                category_index,
                part,
                ..
            } if series.render_type.energy_levels().is_some() => {
                self.energy_label_details(&series, category_index, part, &mut result)?;
            }
            PickedDataRef::ValueLabel { category_index, .. } => {
                self.value_label_details(&series, category_index, &mut result)?;
            }
            // A Feynman part (#234) reports its row from the SSOT; nothing
            // is read back. A vertex reports where it is drawn: its `at`, or
            // the layout's place while it has none (`placed: false`).
            PickedDataRef::FeynmanVertex { vertex_index, .. } => {
                self.renderer
                    .web_feynman_vertex_details(&series, vertex_index, &mut result)?;
            }
            PickedDataRef::FeynmanPropagator {
                propagator_index, ..
            } => {
                self.renderer.web_feynman_propagator_details(
                    &series,
                    propagator_index,
                    &mut result,
                )?;
            }
            PickedDataRef::FeynmanLabel { part, index, .. } => {
                self.renderer
                    .web_feynman_label_details(&series, part, index, &mut result)?;
            }
            // A mesh triangle reports its three vertex indices, read from
            // its index column's `u32` lanes, then their coordinates and its
            // values (one per vertex, or its face value), read back from
            // the GPU columns the draw used (#210).
            PickedDataRef::MeshTriangle { triangle_index, .. } => {
                self.mesh_triangle_details(known, &series, triangle_index, &mut result)?;
            }
            // A polygon (#650) reports its row and, when the series colours
            // by value or category, the value or the category (index and
            // name) its colour column holds, read back from the GPU column
            // the draw used. Never an area or a centroid: those are the
            // host's to derive.
            PickedDataRef::Polygon { polygon_index, .. } => {
                self.polygon_details(known, &series, polygon_index, &mut result)?;
            }
            // An edge (#669) reports its row, its source and target node
            // rows and, when it maps them, its colour and width values,
            // read back from the GPU columns the draw used.
            PickedDataRef::Edge { edge_index, .. } => {
                self.edge_details(known, &series, edge_index, &mut result)?;
            }
            // A molecule bond (#560) reports its two atom rows and its
            // order, read back from the bond columns the draw used.
            PickedDataRef::MoleculeBond { bond_index, .. } => {
                self.renderer
                    .web_molecule_bond_details(known, &series, bond_index, &mut result)?;
            }
            _ => return Ok("null".into()),
        }
        to_js(&result)
    }
}

impl ChartCtx<'_> {
    fn energy_level_details(
        &self,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let records = self.energy_records(&series)?;
        let level = records
            .levels
            .get(*bin_index)
            .ok_or_else(|| web_error("stale", "selected level no longer exists"))?;
        result["index"] = serde_json::json!(bin_index);
        result["part"] = serde_json::json!("level");
        result["id"] = serde_json::json!(level.id);
        result["record"] = serde_json::to_value(level).map_err(js_err)?;
        Ok(())
    }

    fn energy_transition_details(
        &self,
        series: &SeriesConfig,
        point_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let records = self.energy_records(&series)?;
        let transition = records
            .transitions
            .get(*point_index)
            .ok_or_else(|| web_error("stale", "selected transition no longer exists"))?;
        result["index"] = serde_json::json!(point_index);
        result["part"] = serde_json::json!("transition");
        result["id"] = serde_json::json!(transition.id);
        result["record"] = serde_json::to_value(transition).map_err(js_err)?;
        Ok(())
    }

    #[cfg(feature = "monotonic")]
    fn monotonic_point_details(
        &self,
        series: &SeriesConfig,
        point_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let point = self
            .renderer
            .monotonic_chart_ref(self.monotonic_id()?)
            .and_then(|chart| chart.kept_point(&series.series_id, *point_index))
            .map_err(js_err)?;
        result["index"] = serde_json::json!(point_index);
        result["x"] = serde_json::json!(point.map(|(x, _)| x));
        result["y"] = serde_json::json!(point.map(|(_, y)| y).filter(|y| y.is_finite()));
        Ok(())
    }

    fn box_point_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        point_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let Some(points) = series
            .render_type
            .box_plot()
            .and_then(|b| b.points.as_ref())
        else {
            return Err(web_error(
                "internal",
                "internal: the guard matched a box plot with points",
            ));
        };
        let samples = [
            (points.positions.clone(), *point_index),
            (points.values.clone(), *point_index),
        ];
        let values = self.renderer.web_read_selection_samples(known, &samples)?;
        result["index"] = serde_json::json!(point_index);
        result["position"] = serde_json::json!(values[0].is_finite().then_some(values[0]));
        result["value"] = serde_json::json!(values[1].is_finite().then_some(values[1]));
        let config = self.chart_config()?;
        let layer = config.layer_of_series(&series.series_id);
        let groups = config.bar_groups_of(layer);
        let panel = match layer {
            renderer::LayerRef::Subplot(index) | renderer::LayerRef::SubplotOverlay(index, _) => {
                config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config)
            }
            renderer::LayerRef::Base
            | renderer::LayerRef::Overlay(_)
            | renderer::LayerRef::Annotations => config,
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The chart itself.
            _ => config,
        };
        // The axes the layer scales by: an overlay's own or, linked,
        // its chart's.
        let (x_axis, y_axis) = panel.scaling_axes(match layer {
            renderer::LayerRef::Overlay(index) | renderer::LayerRef::SubplotOverlay(_, index) => {
                Some(index)
            }
            _ => None,
        });
        let categories = match groups.direction {
            renderer::CategoryBarDirection::Vertical => &x_axis.categories,
            renderer::CategoryBarDirection::Horizontal => &y_axis.categories,
        };
        let category = (values[0].is_finite() && values[0] >= 0.0)
            .then(|| values[0].round() as usize)
            .and_then(|k| categories.as_deref().and_then(|c| c.get(k)));
        if let Some(category) = category {
            result["category_id"] = serde_json::json!(category.id);
            result["category_label"] = serde_json::json!(category.label);
        }
        result["direction"] = serde_json::json!(groups.direction);
        Ok(())
    }

    fn point_details(
        &self,
        known: &mut SelectionReads,
        series: SeriesConfig,
        point_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        // A colour- or size-mapped point also reports the value its
        // colour or radius was derived from, read back from the
        // same GPU column the draw used.
        let scatter = scatter_style(&series.render_type);
        let color_column = scatter
            .and_then(|scatter| scatter.point_color_map.as_ref())
            .map(|map| map.column.clone());
        let size_map = scatter
            .and_then(|scatter| scatter.point_size_map.as_ref())
            .cloned();
        let size_column = size_map.as_ref().map(|map| map.column.clone());
        let three_d = self.chart_config()?.drawn_z_column(&series).is_some();
        // The segment tables a genomic point's names come from (#645): the
        // `Arc`s of the document's tables, not their segments.
        let genomic_axes = self
            .chart_config()?
            .genomic_axes_of(&series)
            .map(|axis| axis.cloned());
        let mut samples = vec![
            (series.x_column, *point_index),
            (series.y_column, *point_index),
        ];
        if let Some(column) = color_column.clone() {
            samples.push((column, *point_index));
        }
        if let Some(column) = size_column.clone() {
            samples.push((column, *point_index));
        }
        // A point vector reports its components (its z component
        // where it is drawn in 3D, #211) and, when colour mapped,
        // the value its colour came from.
        let vector = match vector_columns(&series.render_type) {
            Some(VectorColumns::Points { u, v, w, color }) => {
                samples.push((u.to_owned(), *point_index));
                samples.push((v.to_owned(), *point_index));
                let w = w.filter(|_| three_d);
                if let Some(w) = w {
                    samples.push((w.to_owned(), *point_index));
                }
                if let Some(color) = color {
                    samples.push((color.to_owned(), *point_index));
                }
                Some((w.is_some(), color.is_some()))
            }
            _ => None,
        };
        // A ternary point reports its third component, and a point
        // with a height column (a 3D chart's) its z, read last.
        let ternary_c = series.render_type.ternary_c_column().is_some();
        if let Some(c) = series.render_type.ternary_c_column() {
            samples.push((c.to_owned(), *point_index));
        }
        let height = series.z_column.clone();
        if let Some(z) = &height {
            samples.push((z.clone(), *point_index));
        }
        // A point on a genomic axis (#645) reports the segment each of its
        // axes names: its index and, from the axis' table, its name.
        let segments = [&series.x_segment_column, &series.y_segment_column].map(|column| {
            column.as_ref().map(|column| {
                samples.push((column.clone(), *point_index));
                samples.len() - 1
            })
        });
        let segments_read = segments.iter().flatten().count();
        let values = self.renderer.web_read_selection_samples(known, &samples)?;
        for ((at, axis), (index_key, name_key)) in segments.into_iter().zip(genomic_axes).zip([
            ("x_segment", "x_segment_name"),
            ("y_segment", "y_segment_name"),
        ]) {
            let Some(at) = at else {
                continue;
            };
            result[index_key] = serde_json::json!(values[at]);
            let name = axis
                .as_ref()
                .zip(Some(values[at]))
                .filter(|(_, v)| *v >= 0.0 && v.fract() == 0.0)
                .and_then(|(axis, v)| axis.segments.get(v as usize))
                .map(|segment| segment.name.as_str());
            result[name_key] = serde_json::json!(name);
        }
        let mut last = values.len() - segments_read;
        if height.is_some() {
            last -= 1;
            result["z"] = serde_json::json!(values[last]);
        }
        if ternary_c {
            result["c"] = serde_json::json!(values[last - 1]);
        }
        result["index"] = serde_json::json!(point_index);
        result["x"] = serde_json::json!(values[0]);
        result["y"] = serde_json::json!(values[1]);
        // A radar vertex also names its category: the angle axis'
        // category at its index.
        if series.render_type.radar().is_some() {
            let config = self.chart_config()?;
            let panel = match config.layer_of_series(&series.series_id) {
                renderer::LayerRef::Subplot(index)
                | renderer::LayerRef::SubplotOverlay(index, _) => config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config),
                renderer::LayerRef::Base
                | renderer::LayerRef::Overlay(_)
                | renderer::LayerRef::Annotations => config,
                // #551: a variant this renderer does not know; covered by
                // `LayerRef::ALL`. The chart itself.
                _ => config,
            };
            let category = panel
                .bottom_x
                .categories
                .as_deref()
                .and_then(|categories| categories.get(*point_index))
                .ok_or_else(|| web_error("stale", "selected category no longer exists"))?;
            result["category_id"] = serde_json::json!(category.id);
            result["category_label"] = serde_json::json!(category.label);
        }
        let mut next = 2;
        if color_column.is_some() {
            result["color_value"] = serde_json::json!(values[next]);
            next += 1;
        }
        if let Some(map) = &size_map {
            let size_value = values[next];
            result["size_value"] = serde_json::json!(size_value);
            // The radius the map gives this value (#312), in
            // logical pixels, the unit of `point_size`: the draw and
            // pick shaders use the same formula. A non-finite value
            // has none, and the draw skips that marker.
            let radius = map.radius_px(size_value);
            result["mapped_radius_px"] = serde_json::json!(radius);
            result["size_hidden"] = serde_json::json!(radius.is_none());
            next += 1;
        }
        if let Some((has_w, colour_mapped)) = vector {
            result["u"] = serde_json::json!(values[next]);
            result["v"] = serde_json::json!(values[next + 1]);
            next += 2;
            if has_w {
                result["w"] = serde_json::json!(values[next]);
                next += 1;
            }
            if colour_mapped {
                result["color_value"] = serde_json::json!(values[next]);
            }
        }
        // A parallel row reports every axis's value (`values`, in
        // axis order) and, mapped, its colour value, read from the
        // GPU columns the draw used (#141).
        if let Some(parallel) = series.render_type.parallel() {
            let mut samples: Vec<(String, usize)> = parallel
                .columns
                .iter()
                .map(|column| (column.clone(), *point_index))
                .collect();
            if let Some(column) = &parallel.color_column {
                samples.push((column.to_owned(), *point_index));
            }
            let read = self.renderer.web_read_selection_samples(known, &samples)?;
            let axes = parallel.columns.len();
            result["values"] = serde_json::json!(read[..axes]);
            if parallel.color_column.is_some() {
                result["color_value"] = serde_json::json!(read[axes]);
            }
        }
        Ok(())
    }

    fn box_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        half: &Option<renderer::data_config::ViolinSide>,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        // A split violin's picked half, as the selection names it.
        if let Some(half) = half {
            result["half"] = serde_json::json!(half);
        }
        let config = self.chart_config()?;
        let layer = config.layer_of_series(&series.series_id);
        let groups = config.bar_groups_of(layer);
        let panel = match layer {
            renderer::LayerRef::Subplot(index) | renderer::LayerRef::SubplotOverlay(index, _) => {
                config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config)
            }
            renderer::LayerRef::Base
            | renderer::LayerRef::Overlay(_)
            | renderer::LayerRef::Annotations => config,
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The chart itself.
            _ => config,
        };
        // The axes the layer scales by: an overlay's own or, linked,
        // its chart's.
        let (x_axis, y_axis) = panel.scaling_axes(match layer {
            renderer::LayerRef::Overlay(index) | renderer::LayerRef::SubplotOverlay(_, index) => {
                Some(index)
            }
            _ => None,
        });
        let categories = match groups.direction {
            renderer::CategoryBarDirection::Vertical => &x_axis.categories,
            renderer::CategoryBarDirection::Horizontal => &y_axis.categories,
        };
        let (positions, record_id) = series.box_plot_columns();
        match categories.as_deref() {
            Some(categories) => {
                let category = categories
                    .get(*bin_index)
                    .ok_or_else(|| web_error("stale", "selected category no longer exists"))?;
                result["category_id"] = serde_json::json!(category.id);
                result["category_label"] = serde_json::json!(category.label);
            }
            // On a numeric position axis (#900) a box is a row: it reports
            // its position, read back from the GPU column the draw used.
            None => {
                let samples = [(positions.to_string(), *bin_index)];
                let values = self.renderer.web_read_selection_samples(known, &samples)?;
                result["position"] =
                    serde_json::json!(values.first().copied().filter(|v| v.is_finite()));
            }
        }
        // The record's present fields, as (name, member column); a
        // violin without boxes has none.
        let mut names = [""; renderer::MAX_RECORD_FIELDS];
        // The reads, filled from the first present field on: a fixed array,
        // no `Vec` (rule 3).
        let mut reads: Option<[(renderer::ColumnHandle, usize); renderer::MAX_RECORD_FIELDS]> =
            None;
        let mut count = 0;
        if !record_id.is_empty() {
            if self.renderer.pool().record(record_id).is_none() {
                return Err(web_error(
                    "stale",
                    "the selected box's record no longer exists",
                ));
            }
            for (name, _) in renderer::BOX_PLOT_RECORD.iter() {
                if let Some(handle) = self.renderer.record_field_handle(record_id, name) {
                    let read = (handle, *bin_index);
                    names[count] = name;
                    reads.get_or_insert([read; renderer::MAX_RECORD_FIELDS])[count] = read;
                    count += 1;
                }
            }
        }
        let values = match &reads {
            Some(reads) => self
                .renderer
                .web_read_handle_samples(known, &reads[..count])?,
            None => Vec::new(),
        };
        result["index"] = serde_json::json!(bin_index);
        for (name, value) in names.iter().zip(&values) {
            // A missing optional statistic (NaN) reads as null.
            result[*name] = serde_json::json!(value.is_finite().then_some(*value));
        }
        result["direction"] = serde_json::json!(groups.direction);
        Ok(())
    }

    /// The pick details of a ribbon link (#649): the columns' values at
    /// its row, and a fixed lane as it is configured.
    #[cfg(feature = "ribbon")]
    fn ribbon_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        use renderer::RibbonLane;
        let Some(ribbon) = series.render_type.ribbon() else {
            return Err(web_error(
                "internal",
                "internal: the guard matched a ribbon series",
            ));
        };
        if let Some(flow) = &ribbon.flow {
            return self.flow_details(known, flow, bin_index, result);
        }
        let [source, target] = ribbon.ends();
        fn lane<'a>(end: &'static str, lane: &'a RibbonLane) -> Option<(&'static str, &'a str)> {
            match lane {
                RibbonLane::Column(id) => Some((end, id.as_str())),
                _ => None,
            }
        }
        let roles = [
            Some(("source_start", source.start.as_str())),
            source.end.as_deref().map(|c| ("source_end", c)),
            source.segment.as_deref().map(|c| ("source_segment", c)),
            lane("source_lane", &source.lane),
            Some(("target_start", target.start.as_str())),
            target.end.as_deref().map(|c| ("target_end", c)),
            target.segment.as_deref().map(|c| ("target_segment", c)),
            lane("target_lane", &target.lane),
            ribbon.weight.as_deref().map(|c| ("weight", c)),
            ribbon
                .color_map
                .as_ref()
                .map(|m| ("color_value", m.column.as_str())),
            ribbon
                .size_map
                .as_ref()
                .map(|m| ("size_value", m.column.as_str())),
        ];
        let mut names = [""; 11];
        let mut samples: [(String, usize); 11] = Default::default();
        let mut count = 0;
        for (name, column) in roles.into_iter().flatten() {
            names[count] = name;
            samples[count] = (column.to_owned(), *bin_index);
            count += 1;
        }
        let values = self
            .renderer
            .web_read_selection_samples(known, &samples[..count])?;
        result["index"] = serde_json::json!(bin_index);
        for (name, value) in names.iter().zip(&values) {
            result[*name] = serde_json::json!(value.is_finite().then_some(*value));
        }
        for (name, end) in [("source_lane", source), ("target_lane", target)] {
            if let RibbonLane::Fixed(value) = end.lane {
                result[name] = serde_json::json!(value.is_finite().then_some(value));
            }
        }
        Ok(())
    }

    /// The pick details of a flow series (#678, #677): a link's nodes and
    /// weight, read back from its layout record on the GPU, or a node's
    /// name and the inflow and outflow its size was laid out from.
    #[cfg(feature = "ribbon")]
    fn flow_details(
        &self,
        known: &mut SelectionReads,
        flow: &renderer::RibbonFlow,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let column = self
            .renderer
            .pool()
            .flow(flow.column.as_str())
            .ok_or_else(|| web_error("stale", "selected flow column no longer exists"))?;
        result["index"] = serde_json::json!(bin_index);
        match &flow.part {
            renderer::FlowPart::Links { .. } => {
                let record = column
                    .record()
                    .ok_or_else(|| web_error("stale", "selected flow column no longer exists"))?;
                // Four pairs per link (SHADER_COMMON.md §5.36).
                let first = bin_index
                    .checked_mul(4)
                    .ok_or_else(|| web_error("stale", "selected link is outside the flow"))?;
                // Pair 0 holds the two nodes as `u32` bits, pair 1 the
                // weight as a `(hi, lo)` pair.
                let nodes = self.renderer.web_read_handle_lanes(
                    known,
                    &[(record, first)],
                    |[f0, f1, f2, f3, t0, t1, t2, t3]| {
                        (
                            u32::from_le_bytes([f0, f1, f2, f3]),
                            u32::from_le_bytes([t0, t1, t2, t3]),
                        )
                    },
                )?;
                let weight = self
                    .renderer
                    .web_read_handle_samples(known, &[(record, first + 1)])?;
                result["from"] = serde_json::json!(nodes[0].0);
                result["to"] = serde_json::json!(nodes[0].1);
                result["weight"] = serde_json::json!(weight[0].is_finite().then_some(weight[0]));
            }
            renderer::FlowPart::Nodes { labels, .. } => {
                let (inflow, outflow) = column.stats().node_totals(*bin_index);
                result["name"] = serde_json::json!(labels.text.get(*bin_index));
                result["inflow"] = serde_json::json!(inflow);
                result["outflow"] = serde_json::json!(outflow);
            }
            // #551: a part this build does not know.
            _ => {}
        }
        Ok(())
    }

    fn range_bar_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        use renderer::data_config::RangeColor;
        let Some(bars) = series.render_type.range_bars() else {
            return Err(web_error(
                "internal",
                "internal: the guard matched a range bar series",
            ));
        };
        let colour = match &bars.color_by {
            RangeColor::Single => None,
            RangeColor::Direction { total, .. } => {
                total.as_ref().map(|t| ("total", t.column.as_str()))
            }
            RangeColor::State { column, .. } => Some(("state", column.as_str())),
            RangeColor::ByRow { .. } => None,
            // #551: a variant this renderer does not know; covered by
            // `RangeColor::ALL`. No colour column.
            _ => None,
        };
        let roles = [
            Some(("position", series.x_column.as_str())),
            Some(("end", series.y_column.as_str())),
            Some(("start", bars.start.as_str())),
            bars.whiskers.as_ref().map(|w| ("low", w.low.as_str())),
            bars.whiskers.as_ref().map(|w| ("high", w.high.as_str())),
            colour,
            bars.progress
                .as_ref()
                .map(|p| ("progress", p.column.as_str())),
            // On a genomic value axis (#645), the row's segment: its index
            // here, its name from the axis' table below.
            series.x_segment_column.as_deref().map(|c| ("x_segment", c)),
            series.y_segment_column.as_deref().map(|c| ("y_segment", c)),
        ];
        let mut names = [""; 9];
        let mut samples: [(String, usize); 9] = Default::default();
        let mut count = 0;
        for (name, column) in roles.into_iter().flatten() {
            names[count] = name;
            samples[count] = (column.to_owned(), *bin_index);
            count += 1;
        }
        let values = self
            .renderer
            .web_read_selection_samples(known, &samples[..count])?;
        result["index"] = serde_json::json!(bin_index);
        for (name, value) in names.iter().zip(&values) {
            result[*name] = serde_json::json!(value.is_finite().then_some(*value));
        }
        let config = self.chart_config()?;
        let layer = config.layer_of_series(&series.series_id);
        let groups = config.bar_groups_of(layer);
        let panel = match layer {
            renderer::LayerRef::Subplot(index) | renderer::LayerRef::SubplotOverlay(index, _) => {
                config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config)
            }
            renderer::LayerRef::Base
            | renderer::LayerRef::Overlay(_)
            | renderer::LayerRef::Annotations => config,
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The chart itself.
            _ => config,
        };
        // The axes the layer scales by: an overlay's own or, linked,
        // its chart's.
        let (x_axis, y_axis) = panel.scaling_axes(match layer {
            renderer::LayerRef::Overlay(index) | renderer::LayerRef::SubplotOverlay(_, index) => {
                Some(index)
            }
            _ => None,
        });
        let categories = match groups.direction {
            renderer::CategoryBarDirection::Vertical => &x_axis.categories,
            renderer::CategoryBarDirection::Horizontal => &y_axis.categories,
        };
        let at = values
            .first()
            .copied()
            .filter(|v| v.is_finite() && *v >= 0.0);
        if let Some(category) = categories
            .as_deref()
            .zip(at)
            .and_then(|(categories, at)| categories.get(at.round() as usize))
        {
            result["category_id"] = serde_json::json!(category.id);
            result["category_label"] = serde_json::json!(category.label);
        }
        result["direction"] = serde_json::json!(groups.direction);
        let genomic_axes = config.genomic_axes_of(series);
        for ((axis, index_key), name_key) in genomic_axes
            .into_iter()
            .zip(["x_segment", "y_segment"])
            .zip(["x_segment_name", "y_segment_name"])
        {
            let Some(at) = names.iter().position(|name| *name == index_key) else {
                continue;
            };
            let name = axis
                .zip(values.get(at).copied())
                .filter(|(_, v)| *v >= 0.0 && v.fract() == 0.0)
                .and_then(|(axis, v)| axis.segments.get(v as usize))
                .map(|segment| segment.name.as_str());
            result[name_key] = serde_json::json!(name);
        }
        Ok(())
    }

    /// A tile matrix entry: its index, its cell (`column` and `row`, the
    /// index columns' values, or the dense layout's place), the category
    /// each names on a categorical axis, its glyph's index and name, and
    /// the values of its colour and size columns. Nothing is derived.
    #[cfg(feature = "tile_matrix")]
    fn tile_matrix_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let Some(tiles) = series.render_type.tile_matrix() else {
            return Err(web_error(
                "internal",
                "internal: the guard matched a tile matrix series",
            ));
        };
        let dense = tiles.dense_columns;
        let roles = [
            Some(("column", series.x_column.as_str())).filter(|_| dense.is_none()),
            Some(("row", series.y_column.as_str())).filter(|_| dense.is_none()),
            tiles.glyph_column.as_deref().map(|c| ("glyph", c)),
            tiles
                .color_map
                .as_ref()
                .map(|m| ("color_value", m.column.as_str())),
            tiles
                .size_map
                .as_ref()
                .map(|m| ("size_value", m.column.as_str())),
        ];
        let mut names = [""; 5];
        let mut samples: [(String, usize); 5] = Default::default();
        let mut count = 0;
        for (name, column) in roles.into_iter().flatten() {
            names[count] = name;
            samples[count] = (column.to_owned(), *index);
            count += 1;
        }
        let values = self
            .renderer
            .web_read_selection_samples(known, &samples[..count])?;
        result["index"] = serde_json::json!(index);
        let mut cell = [None::<f64>; 2];
        let mut glyph = Some(0.0);
        for (name, value) in names[..count].iter().zip(&values) {
            let value = value.is_finite().then_some(*value);
            match *name {
                "column" => cell[0] = value,
                "row" => cell[1] = value,
                "glyph" => glyph = value,
                _ => result[*name] = serde_json::json!(value),
            }
        }
        if let Some(n) = dense.map(|n| n as usize) {
            cell = [Some((index % n) as f64), Some((index / n) as f64)];
        }
        result["column"] = serde_json::json!(cell[0]);
        result["row"] = serde_json::json!(cell[1]);
        let glyph = glyph.filter(|g| *g >= 0.0 && g.fract() == 0.0);
        result["glyph"] = serde_json::json!(glyph);
        if let Some(entry) = glyph.and_then(|g| tiles.glyphs.get(g as usize)) {
            result["glyph_name"] = serde_json::json!(entry.name);
        }
        let config = self.chart_config()?;
        let (x_axis, y_axis) = config.series_chart(&series.series_id).scaling_axes(
            match config.layer_of_series(&series.series_id) {
                renderer::LayerRef::Overlay(index)
                | renderer::LayerRef::SubplotOverlay(_, index) => Some(index),
                _ => None,
            },
        );
        for ((key, axis), at) in [("column", x_axis), ("row", y_axis)].into_iter().zip(cell) {
            if let Some(category) = axis
                .categories
                .as_deref()
                .zip(at.filter(|v| *v >= 0.0))
                .and_then(|(categories, at)| categories.get(at as usize))
            {
                result[format!("{key}_category_id")] = serde_json::json!(category.id);
                result[format!("{key}_category_label")] = serde_json::json!(category.label);
            }
        }
        Ok(())
    }

    fn category_bar_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let config = self.chart_config()?;
        let layer = config.layer_of_series(&series.series_id);
        let groups = config.bar_groups_of(layer);
        let panel = match layer {
            renderer::LayerRef::Subplot(index) | renderer::LayerRef::SubplotOverlay(index, _) => {
                config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config)
            }
            renderer::LayerRef::Base
            | renderer::LayerRef::Overlay(_)
            | renderer::LayerRef::Annotations => config,
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The chart itself.
            _ => config,
        };
        // The axes the layer scales by: an overlay's own or, linked,
        // its chart's.
        let (x_axis, y_axis) = panel.scaling_axes(match layer {
            renderer::LayerRef::Overlay(index) | renderer::LayerRef::SubplotOverlay(_, index) => {
                Some(index)
            }
            _ => None,
        });
        let categories = match groups.direction {
            renderer::CategoryBarDirection::Vertical => &x_axis.categories,
            renderer::CategoryBarDirection::Horizontal => &y_axis.categories,
        };
        let category = categories
            .as_deref()
            .and_then(|categories| categories.get(*bin_index))
            .ok_or_else(|| web_error("stale", "selected category no longer exists"))?;
        result["category_id"] = serde_json::json!(category.id);
        result["category_label"] = serde_json::json!(category.label);
        let (_, values) = series.category_bar_columns(groups.direction);
        let values = self
            .renderer
            .web_read_selection_samples(known, &[(values.to_owned(), *bin_index)])?;
        result["index"] = serde_json::json!(bin_index);
        result["value"] = serde_json::json!(values[0]);
        result["direction"] = serde_json::json!(groups.direction);
        result["mode"] = serde_json::json!(groups.mode);
        Ok(())
    }

    fn energy_label_details(
        &self,
        series: &SeriesConfig,
        category_index: &usize,
        part: &Option<renderer::LabelPart>,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        use renderer::LabelPart;
        let levels = self.energy_records(&series)?;
        let part =
            part.ok_or_else(|| web_error("internal", "an energy-level label names its part"))?;
        let index = *category_index;
        let (id, label) = match part {
            LabelPart::Level => levels.levels.get(index).map(|r| (&r.id, &r.label)),
            LabelPart::Transition => levels.transitions.get(index).map(|r| (&r.id, &r.label)),
            LabelPart::Limit => levels.limits.get(index).map(|r| (&r.id, &r.label)),
            LabelPart::Band => levels.bands.get(index).map(|r| (&r.id, &r.label)),
            // #551: a variant this renderer does not know; covered by
            // `LabelPart::ALL`. Reported as stale.
            _ => None,
        }
        .ok_or_else(|| web_error("stale", "selected label no longer exists"))?;
        let offset = levels
            .label_offset(part, index)
            .ok_or_else(|| web_error("stale", "selected label no longer exists"))?;
        result["index"] = serde_json::json!(index);
        result["part"] = serde_json::to_value(part).map_err(js_err)?;
        result["id"] = serde_json::json!(id);
        result["label"] = serde_json::to_value(label).map_err(js_err)?;
        result["text"] = match label {
            Some(label) => serde_json::json!(
                label
                    .segments
                    .iter()
                    .map(|segment| segment.text)
                    .collect::<String>()
            ),
            None => serde_json::Value::Null,
        };
        result["offset"] = serde_json::json!(offset);
        Ok(())
    }

    fn value_label_details(
        &self,
        series: &SeriesConfig,
        category_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let config = self.chart_config()?;
        let layer = config.layer_of_series(&series.series_id);
        let panel = match layer {
            renderer::LayerRef::Subplot(index) | renderer::LayerRef::SubplotOverlay(index, _) => {
                config
                    .subplots
                    .get(index)
                    .map_or(config, |subplot| &subplot.config)
            }
            renderer::LayerRef::Base
            | renderer::LayerRef::Overlay(_)
            | renderer::LayerRef::Annotations => config,
            // #551: a variant this renderer does not know; covered by
            // `LayerRef::ALL`. The chart itself.
            _ => config,
        };
        // The axes the layer scales by: an overlay's own or, linked,
        // its chart's.
        let (x_axis, y_axis) = panel.scaling_axes(match layer {
            renderer::LayerRef::Overlay(index) | renderer::LayerRef::SubplotOverlay(_, index) => {
                Some(index)
            }
            _ => None,
        });
        let categories = if series.render_type.radar().is_some() {
            &panel.bottom_x.categories
        } else {
            match config.bar_groups_of(layer).direction {
                renderer::CategoryBarDirection::Vertical => &x_axis.categories,
                renderer::CategoryBarDirection::Horizontal => &y_axis.categories,
            }
        };
        let category = categories
            .as_deref()
            .and_then(|categories| categories.get(*category_index))
            .ok_or_else(|| web_error("stale", "selected category no longer exists"))?;
        let text = series
            .value_label_text()
            .and_then(|text| text.get(*category_index))
            .ok_or_else(|| web_error("stale", "selected label no longer exists"))?;
        result["index"] = serde_json::json!(category_index);
        result["category_id"] = serde_json::json!(category.id);
        result["category_label"] = serde_json::json!(category.label);
        result["text"] = serde_json::json!(text);
        result["offset"] = serde_json::json!(series.value_label_offset(*category_index));
        result["label_id"] = serde_json::json!(renderer::data_config::value_label_id(
            &series.series_id,
            *category_index
        ));
        Ok(())
    }

    fn tree_node_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        point_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let tree = series
            .render_type
            .tree()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not a tree"))?;
        result["index"] = serde_json::json!(point_index);
        result["distance"] = match tree.distance_column(series) {
            Some(column) => {
                let values = self
                    .renderer
                    .web_read_selection_samples(known, &[(column.clone(), *point_index)])?;
                serde_json::json!(values[0].is_finite().then_some(values[0]))
            }
            None => serde_json::Value::Null,
        };
        Ok(())
    }

    fn mesh_triangle_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        triangle_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let mesh = series
            .render_type
            .tri_mesh()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not a triangle mesh"))?;
        let indices = self
            .renderer
            .triangle_indices_handle(&mesh.triangles)
            .ok_or_else(|| web_error("stale", "selected triangles no longer exist"))?;
        let first = triangle_index
            .checked_mul(3)
            .ok_or_else(|| web_error("stale", "selected triangle is outside the mesh"))?;
        let corners = self.renderer.web_read_handle_indices(
            known,
            &[(indices, first), (indices, first + 1), (indices, first + 2)],
        )?;
        let faces = mesh.values.at == renderer::MeshValueLocation::Faces;
        // On a 3D chart the triangle's heights too (#210), read last.
        let height = self
            .chart_config()?
            .drawn_z_column(&series)
            .map(str::to_owned);
        let mut samples: [(String, usize); 12] = Default::default();
        for (corner, &vertex) in corners.iter().enumerate() {
            let vertex = vertex as usize;
            samples[corner] = (series.x_column.clone(), vertex);
            samples[3 + corner] = (series.y_column.clone(), vertex);
            samples[6 + corner] = (mesh.values.column.clone(), vertex);
        }
        let mut count = if faces {
            samples[6] = (mesh.values.column.clone(), *triangle_index);
            7
        } else {
            9
        };
        let heights_at = height.map(|z| {
            for (corner, &vertex) in corners.iter().enumerate() {
                samples[count + corner] = (z.clone(), vertex as usize);
            }
            count += 3;
            count - 3
        });
        let values = self
            .renderer
            .web_read_selection_samples(known, &samples[..count])?;
        let finite = |v: f64| v.is_finite().then_some(v);
        result["index"] = serde_json::json!(triangle_index);
        result["vertices"] = serde_json::json!(corners);
        let triple = |i: usize| {
            serde_json::json!([
                finite(values[i]),
                finite(values[i + 1]),
                finite(values[i + 2])
            ])
        };
        result["x"] = triple(0);
        result["y"] = triple(3);
        if faces {
            result["value"] = serde_json::json!(finite(values[6]));
        } else {
            result["values"] = triple(6);
        }
        if let Some(at) = heights_at {
            result["z"] = triple(at);
        }
        result["at"] = serde_json::json!(mesh.values.at);
        Ok(())
    }
}

impl ChartCtx<'_> {
    fn polygon_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        polygon_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        // A fish series' clone selects as a polygon (#674): its row of
        // the fish column, and its colour column the same way.
        let (color_by, column) = match (series.render_type.polygons(), series.render_type.fish()) {
            (Some(polygons), _) => (&polygons.color_by, polygons.polygon_column()),
            (_, Some(fish)) => (&fish.color_by, fish.clone_column()),
            _ => {
                return Err(web_error(
                    "wrong_kind",
                    "selected series is not a polygon or fish series",
                ));
            }
        };
        result["index"] = serde_json::json!(polygon_index);
        let Some(column) = column else {
            return Ok(());
        };
        let value = self
            .renderer
            .web_read_selection_samples(known, &[(column.to_string(), *polygon_index)])?[0];
        let finite = value.is_finite().then_some(value);
        match color_by {
            renderer::PolygonColor::Category { categories, .. } => {
                let index = finite.map(f64::round).filter(|k| *k >= 0.0);
                let category = index.and_then(|k| categories.get(k as usize));
                result["category_index"] = serde_json::json!(index.map(|k| k as u64));
                result["category"] = serde_json::json!(category.map(|c| c.name.as_str()));
            }
            _ => result["value"] = serde_json::json!(finite),
        }
        Ok(())
    }
}

impl ChartCtx<'_> {
    fn edge_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        edge_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let edges = series
            .render_type
            .edges()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not an edge series"))?;
        result["index"] = serde_json::json!(edge_index);
        result["nodes"] = serde_json::json!(edges.nodes);
        let rows = self.renderer.web_read_selection_samples(
            known,
            &[
                (series.x_column.clone(), *edge_index),
                (series.y_column.clone(), *edge_index),
            ],
        )?;
        let row = |value: f64| {
            (value.is_finite() && value >= 0.0 && value.fract() == 0.0).then_some(value as u64)
        };
        result["source"] = serde_json::json!(row(rows[0]));
        result["target"] = serde_json::json!(row(rows[1]));
        let maps = [
            ("value", edges.color_map.as_ref().map(|map| &map.column)),
            (
                "width_value",
                edges.width_map.as_ref().map(|map| &map.column),
            ),
        ];
        for (key, column) in maps {
            if let Some(column) = column {
                let value = self
                    .renderer
                    .web_read_selection_samples(known, &[(column.clone(), *edge_index)])?[0];
                result[key] = serde_json::json!(value.is_finite().then_some(value));
            }
        }
        Ok(())
    }
}

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait SelectionDetailsPage {
    fn web_histogram_bin_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
    fn web_matrix_cell_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        x_index: &usize,
        y_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
    fn web_feynman_vertex_details(
        &self,
        series: &SeriesConfig,
        vertex_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
    fn web_feynman_propagator_details(
        &self,
        series: &SeriesConfig,
        propagator_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
    fn web_feynman_label_details(
        &self,
        series: &SeriesConfig,
        part: &renderer::FeynmanLabelPart,
        index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
    fn web_molecule_bond_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bond_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue>;
}

impl SelectionDetailsPage for WindowedRenderer<'static> {
    fn web_histogram_bin_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bin_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let renderer::DataRenderType::Histogram(renderer::HistogramSeries { bar, .. }) =
            &series.render_type
        else {
            return Err(web_error(
                "wrong_kind",
                "selected series is not a histogram",
            ));
        };
        let (edges, heights) = match bar.orientation {
            renderer::data_config::BarOrientation::Vertical => (&series.x_column, &series.y_column),
            renderer::data_config::BarOrientation::Horizontal => {
                (&series.y_column, &series.x_column)
            }
        };
        let values = self.web_read_selection_samples(
            known,
            &[
                (edges.clone(), *bin_index),
                (edges.clone(), bin_index + 1),
                (heights.clone(), *bin_index),
            ],
        )?;
        result["index"] = serde_json::json!(bin_index);
        result["bin_start"] = serde_json::json!(values[0]);
        result["bin_end"] = serde_json::json!(values[1]);
        result["value"] = serde_json::json!(values[2]);
        result["orientation"] = serde_json::json!(bar.orientation);
        Ok(())
    }

    fn web_matrix_cell_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        x_index: &usize,
        y_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        use renderer::data_config::{GridLayout, MatrixOrientation};
        // A field's matrix, or a grid vector's `u` grid with its `v`
        // grid and colour grid beside it.
        let image = series.render_type.rgb_image();
        let (matrix, vector) = match &series.render_type {
            DataRenderType::Field(renderer::data_config::FieldSeries { matrix, .. }) => {
                (matrix, None)
            }
            // An image's lattice is its red grid's; the green and
            // blue values are read beside it (#139).
            DataRenderType::RgbImage(RgbImageSeries { red, .. }) => (red, None),
            // A channel image's is its first channel's; every channel's
            // value is read beside it (#662).
            DataRenderType::ChannelImage(channel_image) => match channel_image.channels.first() {
                Some(channel) => (&channel.matrix, None),
                None => return Err(web_error("stale", "selected image has no channel")),
            },
            rt => match vector_columns(rt) {
                Some(VectorColumns::Grid { u, v, color }) => (u, Some((v, color))),
                _ => return Err(web_error("wrong_kind", "selected series is not a grid")),
            },
        };
        let across_x = matches!(matrix.orientation, MatrixOrientation::ColumnsAreY);
        let column_index = if across_x { *y_index } else { *x_index };
        let sample_index = if across_x { *x_index } else { *y_index };
        let grid_column = |grid: &renderer::data_config::MatrixRef| {
            grid.columns
                .get(column_index)
                .cloned()
                .ok_or_else(|| web_error("stale", "selected cell no longer exists"))
        };
        let mut samples = vec![
            (series.x_column.clone(), *x_index),
            (series.y_column.clone(), *y_index),
            (grid_column(matrix)?, sample_index),
        ];
        let edges = matches!(matrix.grid_layout, GridLayout::Edges);
        if edges {
            samples.extend([
                (series.x_column.clone(), x_index + 1),
                (series.y_column.clone(), y_index + 1),
            ]);
        }
        // A hexagonal grid's odd columns are raised by half the row
        // pitch (#134): the centre reported is the raised one.
        let hexagonal = matches!(matrix.grid_layout, GridLayout::Hexagonal);
        if hexagonal {
            samples.extend([(series.y_column.clone(), 0), (series.y_column.clone(), 1)]);
        }
        if let Some((v, color)) = vector {
            samples.push((grid_column(v)?, sample_index));
            if let Some(color) = color {
                samples.push((grid_column(color)?, sample_index));
            }
        }
        if let Some([_, green, blue]) = image {
            samples.push((grid_column(green)?, sample_index));
            samples.push((grid_column(blue)?, sample_index));
        }
        let channels = match &series.render_type {
            DataRenderType::ChannelImage(channel_image) => channel_image.channels.len(),
            _ => 0,
        };
        for k in 1..channels {
            if let Some(grid) = series.render_type.image_grid(k) {
                samples.push((grid_column(grid)?, sample_index));
            }
        }
        // A surface coloured by a second grid also reports the value
        // its colour came from.
        let surface_color = series
            .render_type
            .surface_style()
            .and_then(|style| style.color_matrix.as_ref())
            .filter(|_| vector.is_none());
        if let Some(color) = surface_color {
            samples.push((grid_column(color)?, sample_index));
        }
        let values = self.web_read_selection_samples(known, &samples)?;
        result["x_index"] = serde_json::json!(x_index);
        result["y_index"] = serde_json::json!(y_index);
        result["x"] = serde_json::json!(if edges {
            (values[0] + values[3]) * 0.5
        } else {
            values[0]
        });
        result["y"] = serde_json::json!(if edges {
            (values[1] + values[4]) * 0.5
        } else if hexagonal {
            values[1] + (x_index % 2) as f64 * (values[4] - values[3]) * 0.5
        } else {
            values[1]
        });
        let mut next = if edges || hexagonal { 5 } else { 3 };
        match vector {
            None if channels > 0 => {
                // Every channel's value, hidden ones too, in channel order.
                result["channels"] = std::iter::once(values[2])
                    .chain(values[next..next + channels - 1].iter().copied())
                    .collect();
            }
            None if image.is_some() => {
                result["red"] = serde_json::json!(values[2]);
                result["green"] = serde_json::json!(values[next]);
                result["blue"] = serde_json::json!(values[next + 1]);
            }
            None => {
                result["value"] = serde_json::json!(values[2]);
                if surface_color.is_some() {
                    result["color_value"] = serde_json::json!(values[next]);
                }
            }
            Some((_, color)) => {
                result["u"] = serde_json::json!(values[2]);
                result["v"] = serde_json::json!(values[next]);
                next += 1;
                if color.is_some() {
                    result["color_value"] = serde_json::json!(values[next]);
                }
            }
        }
        Ok(())
    }

    fn web_feynman_vertex_details(
        &self,
        series: &SeriesConfig,
        vertex_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let diagram = series
            .render_type
            .feynman()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not a Feynman diagram"))?;
        let vertex = diagram
            .vertices
            .get(*vertex_index)
            .ok_or_else(|| web_error("stale", "selected vertex no longer exists"))?;
        // The wrapper commits every layout on registration, so this
        // reads `at` without allocating; a host-built document
        // without it lays the diagram out once.
        let position = match vertex.at {
            Some(at) => at,
            #[cfg(feature = "feynman")]
            None => diagram.positions().map_err(js_err)?[*vertex_index],
            #[cfg(not(feature = "feynman"))]
            None => {
                return Err(web_error(
                    "unsupported",
                    "Feynman diagrams need the `feynman` feature",
                ));
            }
        };
        result["index"] = serde_json::json!(vertex_index);
        result["id"] = serde_json::json!(vertex.id);
        result["role"] = serde_json::to_value(vertex.role).map_err(js_err)?;
        result["position"] = serde_json::json!(position);
        result["placed"] = serde_json::json!(vertex.at.is_some());
        Ok(())
    }

    fn web_feynman_propagator_details(
        &self,
        series: &SeriesConfig,
        propagator_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let diagram = series
            .render_type
            .feynman()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not a Feynman diagram"))?;
        let propagator = diagram
            .propagators
            .get(*propagator_index)
            .ok_or_else(|| web_error("stale", "selected propagator no longer exists"))?;
        result["index"] = serde_json::json!(propagator_index);
        result["id"] = serde_json::json!(propagator.id);
        result["from"] = serde_json::json!(propagator.from);
        result["to"] = serde_json::json!(propagator.to);
        result["particle"] = serde_json::to_value(propagator.particle).map_err(js_err)?;
        result["bend"] = serde_json::json!(propagator.bend);
        Ok(())
    }

    fn web_feynman_label_details(
        &self,
        series: &SeriesConfig,
        part: &renderer::FeynmanLabelPart,
        index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let diagram = series
            .render_type
            .feynman()
            .ok_or_else(|| web_error("wrong_kind", "selected series is not a Feynman diagram"))?;
        let offset = diagram
            .label_offset(*part, *index)
            .ok_or_else(|| web_error("stale", "selected label no longer exists"))?;
        result["index"] = serde_json::json!(index);
        result["part"] = serde_json::to_value(part).map_err(js_err)?;
        result["offset"] = serde_json::json!(offset);
        Ok(())
    }

    fn web_molecule_bond_details(
        &self,
        known: &mut SelectionReads,
        series: &SeriesConfig,
        bond_index: &usize,
        result: &mut serde_json::Value,
    ) -> Result<(), JsValue> {
        let bonds = series
            .render_type
            .molecule()
            .and_then(|molecule| molecule.bonds.as_ref())
            .ok_or_else(|| web_error("wrong_kind", "selected series has no molecule bonds"))?;
        let mut samples: [(String, usize); 3] = Default::default();
        samples[0] = (bonds.from.clone(), *bond_index);
        samples[1] = (bonds.to.clone(), *bond_index);
        let count = match &bonds.order {
            Some(order) => {
                samples[2] = (order.clone(), *bond_index);
                3
            }
            None => 2,
        };
        let values = self.web_read_selection_samples(known, &samples[..count])?;
        let atom = |v: f64| (v.is_finite() && v >= 0.0 && v.fract() == 0.0).then_some(v as u64);
        result["index"] = serde_json::json!(bond_index);
        result["atoms"] = serde_json::json!([atom(values[0]), atom(values[1])]);
        if count == 3 {
            result["order"] = serde_json::json!(values[2].is_finite().then_some(values[2]));
        }
        Ok(())
    }
}

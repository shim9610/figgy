//! Generated from the page API (#722): a page with one chart, its calls
//! forwarded with the chart's id, so each browser test keeps one chart on
//! its own page as before. Multi-chart tests use `FiggyPage` directly.
#![allow(dead_code, clippy::too_many_arguments)]

use figgy::*;
use wasm_bindgen::JsValue;

pub struct PageChart {
    pub page: FiggyPage,
    pub id: String,
}

impl PageChart {
    pub fn get_config(&mut self) -> Result<JsValue, JsValue> {
        self.page.get_config(&self.id)
    }

    pub fn get_config_json(&mut self) -> Result<String, JsValue> {
        self.page.get_config_json(&self.id)
    }

    pub fn set_config(&mut self, config: JsValue) -> Result<(), JsValue> {
        self.page.set_config(&self.id, config)
    }

    pub fn set_config_json(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_config_json(&self.id, text)
    }

    pub fn get_series(&mut self) -> Result<JsValue, JsValue> {
        self.page.get_series(&self.id)
    }

    pub fn get_series_json(&mut self) -> Result<String, JsValue> {
        self.page.get_series_json(&self.id)
    }

    pub fn set_series(&mut self, series: JsValue) -> Result<(), JsValue> {
        self.page.set_series(&self.id, series)
    }

    pub fn set_series_json(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_series_json(&self.id, text)
    }

    pub fn set_categorical_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        self.page
            .set_categorical_document(&self.id, document, options)
    }

    pub fn set_boxplot_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        self.page.set_boxplot_document(&self.id, document, options)
    }

    pub fn set_radar_document(
        &mut self,
        document: JsValue,
        options: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        self.page.set_radar_document(&self.id, document, options)
    }

    #[cfg(feature = "debug-api")]
    pub fn wait_submitted_work(&self) -> js_sys::Promise {
        self.page.wait_submitted_work()
    }

    pub async fn ensure_extent_engine(&mut self) -> Result<(), JsValue> {
        super::page_chart_steps::prewarm(&mut self.page, &self.id, "extent", None).await
    }

    pub fn frame_complete(&mut self) -> bool {
        self.page.frame_complete()
    }

    pub fn pipeline_status(&mut self) -> Result<JsValue, JsValue> {
        self.page.pipeline_status()
    }

    pub fn pipeline_failures(&mut self) -> Result<js_sys::Array, JsValue> {
        self.page.pipeline_failures()
    }

    pub fn readiness(&mut self) -> FiggyReadiness {
        self.page.readiness()
    }

    pub async fn prewarm_all_with_progress(
        &mut self,
        on_event: js_sys::Function,
    ) -> Result<(), JsValue> {
        super::page_chart_steps::prewarm(&mut self.page, &self.id, "all", Some(on_event)).await
    }

    pub async fn prewarm_all(&mut self) -> Result<(), JsValue> {
        super::page_chart_steps::prewarm(&mut self.page, &self.id, "all", None).await
    }

    pub fn frame(&mut self) -> Result<(), JsValue> {
        self.page.frame(&self.id)
    }

    pub fn set_clear_color(&mut self, color: JsValue) -> Result<(), JsValue> {
        self.page.set_clear_color(&self.id, color)
    }

    pub fn fit_layout(&mut self, sources: Option<js_sys::Array>) -> Result<(), JsValue> {
        self.page.fit_layout(&self.id, sources)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        self.page.resize(&self.id, width, height)
    }

    pub fn shader_set(&mut self) -> String {
        self.page.shader_set()
    }

    pub fn require_shader_set(&mut self, shaders: JsValue) -> Result<(), JsValue> {
        self.page.require_shader_set(shaders)
    }

    pub fn register_font(&mut self, bytes: &[u8]) -> Result<Vec<String>, JsValue> {
        self.page.register_font(bytes)
    }

    pub fn set_pool_auto_growth(&mut self, enabled: bool) {
        self.page.set_pool_auto_growth(enabled)
    }

    pub fn gpu_memory_status(&mut self) -> Result<JsValue, JsValue> {
        self.page.gpu_memory_status()
    }

    pub fn set_series_label(&mut self, series_id: &str, label: &str) -> Result<bool, JsValue> {
        self.page.set_series_label(&self.id, series_id, label)
    }

    pub fn remove_series(&mut self, series_id: &str) -> Result<bool, JsValue> {
        self.page.remove_series(&self.id, series_id)
    }

    pub fn set_contour_nice_levels(
        &mut self,
        series_id: &str,
        target_count: usize,
        use_colormap_colors: bool,
    ) -> Result<u32, JsValue> {
        self.page
            .set_contour_nice_levels(&self.id, series_id, target_count, use_colormap_colors)
    }

    pub fn series_draw_info(&mut self, series_id: &str) -> Result<JsValue, JsValue> {
        self.page.series_draw_info(&self.id, series_id)
    }

    pub fn begin_column_upload(&mut self, column: JsValue) -> Result<ColumnUploadHandle, JsValue> {
        self.page.begin_column_upload(column)
    }

    pub fn column_revision(&mut self, id: &str) -> Option<f64> {
        self.page.column_revision(id)
    }

    pub fn register_column_f32(&mut self, id: &str, data: &[f32]) -> Result<(), JsValue> {
        self.page
            .register_column_f32(id, js_sys::Float32Array::from(data))
    }

    pub fn register_column_f64(&mut self, id: &str, data: &[f64]) -> Result<(), JsValue> {
        self.page
            .register_column_f64(id, js_sys::Float64Array::from(data))
    }

    pub fn register_columns_f32(
        &mut self,
        ids: Vec<String>,
        data: &[f32],
        values_per_column: usize,
    ) -> Result<(), JsValue> {
        self.page
            .register_columns_f32(ids, js_sys::Float32Array::from(data), values_per_column)
    }

    pub fn register_columns_f64(
        &mut self,
        ids: Vec<String>,
        data: &[f64],
        values_per_column: usize,
    ) -> Result<(), JsValue> {
        self.page
            .register_columns_f64(ids, js_sys::Float64Array::from(data), values_per_column)
    }

    pub fn update_register_column_f32(&mut self, id: &str, data: &[f32]) -> Result<(), JsValue> {
        self.page
            .update_register_column_f32(id, js_sys::Float32Array::from(data))
    }

    pub fn update_register_column_f64(&mut self, id: &str, data: &[f64]) -> Result<(), JsValue> {
        self.page
            .update_register_column_f64(id, js_sys::Float64Array::from(data))
    }

    pub fn register_record(&mut self, id: &str, fields: JsValue) -> Result<(), JsValue> {
        self.page.register_record(id, fields)
    }

    pub fn register_ragged(
        &mut self,
        id: &str,
        values: &[f64],
        offsets: &[f64],
    ) -> Result<(), JsValue> {
        self.page.register_ragged(
            id,
            js_sys::Float64Array::from(values),
            js_sys::Float64Array::from(offsets),
        )
    }

    pub fn register_triangles(&mut self, id: &str, indices: &[u32]) -> Result<(), JsValue> {
        self.page
            .register_triangles(id, js_sys::Uint32Array::from(indices))
    }

    pub fn remove_triangles(&mut self, id: &str) -> Result<bool, JsValue> {
        self.page.remove_triangles(id)
    }

    pub fn register_tree(&mut self, id: &str, parents: &[u32]) -> Result<(), JsValue> {
        self.page
            .register_tree(id, js_sys::Uint32Array::from(parents))
    }

    pub fn remove_tree(&mut self, id: &str) -> Result<bool, JsValue> {
        self.page.remove_tree(id)
    }

    pub fn register_fish(&mut self, id: &str, rows: &[f64], times: u32) -> Result<(), JsValue> {
        self.page
            .register_fish(id, js_sys::Float64Array::from(rows), times)
    }

    pub fn remove_fish(&mut self, id: &str) -> Result<bool, JsValue> {
        self.page.remove_fish(id)
    }

    pub fn remove_column(&mut self, id: &str) -> Result<bool, JsValue> {
        self.page.remove_column(id)
    }

    #[cfg(feature = "debug-api")]
    pub fn load_demo(&mut self) -> Result<(), JsValue> {
        self.page.load_demo(&self.id)
    }

    pub fn begin_columns_transaction(
        &mut self,
        max_chunk_bytes: f64,
    ) -> Result<ColumnTransaction, JsValue> {
        self.page
            .begin_columns_transaction(&self.id, max_chunk_bytes)
    }

    pub fn auto_fit_x(&mut self, column: &str, padding: f64) -> Result<(), JsValue> {
        self.page.auto_fit_x(&self.id, column, padding)
    }

    pub fn auto_fit_y(&mut self, column: &str, padding: f64) -> Result<(), JsValue> {
        self.page.auto_fit_y(&self.id, column, padding)
    }

    pub fn auto_fit_overlay_y(
        &mut self,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.page
            .auto_fit_overlay_y(&self.id, layer, column, padding)
    }

    pub fn auto_fit_overlay_x(
        &mut self,
        layer: usize,
        column: &str,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.page
            .auto_fit_overlay_x(&self.id, layer, column, padding)
    }

    pub fn auto_fit_subplot(
        &mut self,
        index: usize,
        axis: &str,
        columns: Vec<String>,
        padding: f64,
    ) -> Result<(), JsValue> {
        self.page
            .auto_fit_subplot(&self.id, index, axis, columns, padding)
    }

    pub fn fit_ranges(&mut self) -> Result<(), JsValue> {
        self.page.fit_ranges(&self.id)
    }

    pub fn fit_config(&mut self, config_json: JsValue, padding: f64) -> Result<JsValue, JsValue> {
        self.page.fit_config(&self.id, config_json, padding)
    }

    pub fn fit_y_axes_config(
        &mut self,
        config_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        self.page.fit_y_axes_config(&self.id, config_json, padding)
    }

    pub fn fit_config_scoped(
        &mut self,
        config_json: JsValue,
        scope_json: JsValue,
        padding: f64,
    ) -> Result<JsValue, JsValue> {
        self.page
            .fit_config_scoped(&self.id, config_json, scope_json, padding)
    }

    pub fn fit_point_size_domain(&mut self, series_id: &str) -> Result<(), JsValue> {
        self.page.fit_point_size_domain(&self.id, series_id)
    }

    pub fn fit_vector_scale(&mut self, series_id: &str, target: f64) -> Result<(), JsValue> {
        self.page.fit_vector_scale(&self.id, series_id, target)
    }

    pub async fn auto_fit_all(&mut self, padding: f64) -> Result<(), JsValue> {
        super::page_chart_steps::auto_fit_all(&mut self.page, &self.id, padding).await
    }

    pub fn auto_fit_colorbar(&mut self, padding: f64) -> Result<(), JsValue> {
        self.page.auto_fit_colorbar(&self.id, padding)
    }

    pub fn set_title(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_title(&self.id, text)
    }

    pub fn set_x_title(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_x_title(&self.id, text)
    }

    pub fn set_y_title(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_y_title(&self.id, text)
    }

    pub fn set_colorbar_title(&mut self, text: &str) -> Result<(), JsValue> {
        self.page.set_colorbar_title(&self.id, text)
    }

    pub fn set_colorbar_axis(&mut self, json: JsValue) -> Result<(), JsValue> {
        self.page.set_colorbar_axis(&self.id, json)
    }

    pub fn apply_axis_preset(&mut self, preset: AxisPreset) -> Result<(), JsValue> {
        self.page.apply_axis_preset(&self.id, preset)
    }

    pub fn apply_color_cycle(&mut self, cycle: ColorCycle) -> Result<(), JsValue> {
        self.page.apply_color_cycle(&self.id, cycle)
    }

    pub fn apply_publication_3d(&mut self) -> Result<bool, JsValue> {
        self.page.apply_publication_3d(&self.id)
    }

    pub fn reset_legend_from_series_labels(&mut self) -> Result<(), JsValue> {
        self.page.reset_legend_from_series_labels(&self.id)
    }

    pub fn annotations(&mut self) -> Result<JsValue, JsValue> {
        self.page.annotations(&self.id)
    }

    pub fn hit_annotation(&mut self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        self.page.hit_annotation(&self.id, x, y)
    }

    pub fn select_annotation(&mut self, id: Option<String>) -> Result<(), JsValue> {
        self.page.select_annotation(&self.id, id)
    }

    pub fn selected_annotation(&mut self) -> Result<Option<String>, JsValue> {
        self.page.selected_annotation(&self.id)
    }

    pub fn annotation_ids(&mut self) -> Result<js_sys::Array, JsValue> {
        self.page.annotation_ids(&self.id)
    }

    pub fn annotation_handle(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.page.annotation_handle(&self.id, id, x, y)
    }

    pub fn annotation_vertex(
        &mut self,
        id: &str,
        x: f32,
        y: f32,
    ) -> Result<Option<String>, JsValue> {
        self.page.annotation_vertex(&self.id, id, x, y)
    }

    pub fn drag_annotation(
        &mut self,
        id: &str,
        dx: f32,
        dy: f32,
        handle: Option<String>,
    ) -> Result<bool, JsValue> {
        self.page.drag_annotation(&self.id, id, dx, dy, handle)
    }

    pub fn add_annotation(&mut self, item: JsValue) -> Result<String, JsValue> {
        self.page.add_annotation(&self.id, item)
    }

    pub fn add_corner_note(&mut self, text: JsValue, corner: &str) -> Result<String, JsValue> {
        self.page.add_corner_note(&self.id, text, corner)
    }

    pub fn set_annotation(&mut self, id: &str, item: JsValue) -> Result<(), JsValue> {
        self.page.set_annotation(&self.id, id, item)
    }

    pub fn remove_annotation(&mut self, id: &str) -> Result<(), JsValue> {
        self.page.remove_annotation(&self.id, id)
    }

    pub fn set_annotations_visible(&mut self, visible: bool) -> Result<(), JsValue> {
        self.page.set_annotations_visible(&self.id, visible)
    }

    pub fn pointer_to_anchor(&mut self, x: f32, y: f32, kind: &str) -> Result<JsValue, JsValue> {
        self.page.pointer_to_anchor(&self.id, x, y, kind)
    }

    pub fn annotation_warnings(&mut self) -> Result<JsValue, JsValue> {
        self.page.annotation_warnings(&self.id)
    }

    pub fn decoration_bounds(&mut self, target: &str) -> Result<JsValue, JsValue> {
        self.page.decoration_bounds(&self.id, target)
    }

    pub fn set_subplot_area(&mut self, index: usize, area: JsValue) -> Result<(), JsValue> {
        self.page.set_subplot_area(&self.id, index, area)
    }

    pub fn subplot_area(&mut self, index: usize) -> Result<JsValue, JsValue> {
        self.page.subplot_area(&self.id, index)
    }

    pub fn set_subplot_dock(&mut self, index: usize, dock: JsValue) -> Result<(), JsValue> {
        self.page.set_subplot_dock(&self.id, index, dock)
    }

    pub fn subplot_dock(&mut self, index: usize) -> Result<JsValue, JsValue> {
        self.page.subplot_dock(&self.id, index)
    }

    pub fn set_background(&mut self, color: JsValue) -> Result<(), JsValue> {
        self.page.set_background(&self.id, color)
    }

    pub fn apply_theme(&mut self, name: &str) -> Result<(), JsValue> {
        self.page.apply_theme(&self.id, name)
    }

    pub fn apply_theme_to(&mut self, name: &str, scope: JsValue) -> Result<(), JsValue> {
        self.page.apply_theme_to(&self.id, name, scope)
    }

    pub fn theme(&mut self, name: &str) -> Result<JsValue, JsValue> {
        self.page.theme(&self.id, name)
    }

    pub fn theme_with_palette(
        &mut self,
        name: &str,
        cycle: ColorCycle,
    ) -> Result<JsValue, JsValue> {
        self.page.theme_with_palette(&self.id, name, cycle)
    }

    pub fn subplot_theme(&mut self, index: usize, name: &str) -> Result<JsValue, JsValue> {
        self.page.subplot_theme(&self.id, index, name)
    }

    pub fn apply_custom_theme(&mut self, theme: JsValue) -> Result<(), JsValue> {
        self.page.apply_custom_theme(&self.id, theme)
    }

    pub fn apply_custom_theme_to(&mut self, theme: JsValue, scope: JsValue) -> Result<(), JsValue> {
        self.page.apply_custom_theme_to(&self.id, theme, scope)
    }

    pub fn theme_names(&mut self) -> js_sys::Array {
        self.page.theme_names()
    }

    pub fn set_subplot_background(&mut self, index: usize, color: JsValue) -> Result<(), JsValue> {
        self.page.set_subplot_background(&self.id, index, color)
    }

    pub fn set_subplot_text_scale(&mut self, index: usize, mode: &str) -> Result<(), JsValue> {
        self.page.set_subplot_text_scale(&self.id, index, mode)
    }

    pub fn subplot_text_scale(&mut self, index: usize) -> Result<String, JsValue> {
        self.page.subplot_text_scale(&self.id, index)
    }

    pub fn subplot_text_factor(&mut self, index: usize) -> Result<f32, JsValue> {
        self.page.subplot_text_factor(&self.id, index)
    }

    pub fn insets(&mut self) -> Result<js_sys::Array, JsValue> {
        self.page.insets(&self.id)
    }

    pub fn annotation_preview(&mut self, item: JsValue) -> Result<JsValue, JsValue> {
        self.page.annotation_preview(&self.id, item)
    }

    pub fn convert_annotation_anchor(
        &mut self,
        item: JsValue,
        anchor_kind: &str,
    ) -> Result<JsValue, JsValue> {
        self.page
            .convert_annotation_anchor(&self.id, item, anchor_kind)
    }

    pub fn inspect_document_layout(
        &mut self,
        config: Option<JsValue>,
        surface_width: Option<f64>,
        surface_height: Option<f64>,
    ) -> Result<JsValue, JsValue> {
        self.page
            .inspect_document_layout(&self.id, config, surface_width, surface_height)
    }

    pub fn panel_at(&mut self, x: f32, y: f32) -> Result<JsValue, JsValue> {
        self.page.panel_at(&self.id, x, y)
    }

    pub fn data_area_rect(&mut self) -> Result<JsValue, JsValue> {
        self.page.data_area_rect(&self.id)
    }

    pub fn legend_entry(&mut self, series_id: &str) -> Result<JsValue, JsValue> {
        self.page.legend_entry(&self.id, series_id)
    }

    pub fn render_warnings(&mut self) -> Result<JsValue, JsValue> {
        self.page.render_warnings(&self.id)
    }

    pub fn begin_stream_export(
        &mut self,
        scale: f32,
        max_primitives_per_chunk: f64,
    ) -> Result<StreamingOperationHandle, JsValue> {
        self.page
            .begin_stream_export(&self.id, scale, max_primitives_per_chunk)
    }

    pub async fn finish_stream_export(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<js_sys::Uint8Array, JsValue> {
        self.page.finish_stream_export(handle).await
    }

    #[cfg(feature = "monotonic")]
    pub fn set_monotonic(&mut self, source: JsValue, range: JsValue) -> Result<JsValue, JsValue> {
        self.page.set_monotonic(&self.id, source, range)
    }

    #[cfg(feature = "monotonic")]
    pub fn append_monotonic(
        &mut self,
        samples: JsValue,
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.page.append_monotonic(&self.id, samples, options)
    }

    #[cfg(feature = "monotonic")]
    pub fn set_monotonic_groups(
        &mut self,
        sources: js_sys::Array,
        range: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.page.set_monotonic_groups(&self.id, sources, range)
    }

    #[cfg(feature = "monotonic")]
    pub fn append_monotonic_groups(
        &mut self,
        samples: js_sys::Array,
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.page
            .append_monotonic_groups(&self.id, samples, options)
    }

    #[cfg(feature = "monotonic")]
    pub fn set_monotonic_document(
        &mut self,
        config_json: JsValue,
        series_json: JsValue,
    ) -> Result<(), JsValue> {
        self.page
            .set_monotonic_document(&self.id, config_json, series_json)
    }

    #[cfg(feature = "monotonic")]
    pub fn clear_monotonic_document(&mut self) -> Result<(), JsValue> {
        self.page.clear_monotonic_document(&self.id)
    }

    #[cfg(feature = "monotonic")]
    pub fn resize_monotonic(
        &mut self,
        width: u32,
        height: u32,
        sources: js_sys::Array,
        plot_area: JsValue,
    ) -> Result<(), JsValue> {
        self.page
            .resize_monotonic(&self.id, width, height, sources, plot_area)
    }

    #[cfg(feature = "monotonic")]
    pub fn take_plot_resize_request(&mut self) -> Result<Option<JsValue>, JsValue> {
        self.page.take_plot_resize_request(&self.id)
    }

    #[cfg(feature = "monotonic")]
    pub fn monotonic_groups(&mut self) -> Result<JsValue, JsValue> {
        self.page.monotonic_groups(&self.id)
    }

    #[cfg(feature = "monotonic")]
    pub fn needs_source(&mut self) -> Result<JsValue, JsValue> {
        self.page.needs_source(&self.id)
    }

    pub fn set_active_layer(&mut self, layer: JsValue) -> Result<JsValue, JsValue> {
        self.page.set_active_layer(&self.id, layer)
    }

    pub fn active_layer(&mut self) -> Result<JsValue, JsValue> {
        self.page.active_layer(&self.id)
    }

    pub fn hit_test(&mut self, x: f32, y: f32) -> Result<Option<String>, JsValue> {
        self.page.hit_test(&self.id, x, y)
    }

    pub fn step_selection(&mut self, dx: i32, dy: i32) -> Result<bool, JsValue> {
        self.page.step_selection(&self.id, dx, dy)
    }

    pub fn zoom_view(&mut self, factor: f64) -> Result<bool, JsValue> {
        self.page.zoom_view(&self.id, factor)
    }

    pub async fn prewarm_gpu_picking(&mut self) -> Result<(), JsValue> {
        super::page_chart_steps::prewarm(&mut self.page, &self.id, "picking", None).await
    }

    pub async fn pick_point(
        &mut self,
        x: f32,
        y: f32,
        max_distance_px: f32,
    ) -> Result<JsValue, JsValue> {
        super::page_chart_steps::pick(&mut self.page, &self.id, x, y, max_distance_px, false).await
    }

    pub fn press_value_label(&mut self, label_id: &str) -> Result<bool, JsValue> {
        self.page.press_value_label(&self.id, label_id)
    }

    pub fn press_range_link(
        &mut self,
        series_id: &str,
        index: usize,
        extent_px: Option<f32>,
    ) -> Result<bool, JsValue> {
        self.page
            .press_range_link(&self.id, series_id, index, extent_px)
    }

    pub fn set_link_exit_offset(
        &mut self,
        series_id: &str,
        index: usize,
        offset: Option<f32>,
    ) -> Result<bool, JsValue> {
        self.page
            .set_link_exit_offset(&self.id, series_id, index, offset)
    }

    pub fn press_feynman(
        &mut self,
        series_id: &str,
        kind: &str,
        index: usize,
        part: Option<String>,
    ) -> Result<bool, JsValue> {
        self.page
            .press_feynman(&self.id, series_id, kind, index, part)
    }

    pub fn place_feynman_vertices(&mut self, series_id: &str) -> Result<bool, JsValue> {
        self.page.place_feynman_vertices(&self.id, series_id)
    }

    pub fn press_energy_label(
        &mut self,
        series_id: &str,
        part: &str,
        index: usize,
    ) -> Result<bool, JsValue> {
        self.page
            .press_energy_label(&self.id, series_id, part, index)
    }

    pub fn next_view_point_index(
        &mut self,
        source_id: Option<String>,
        series_id: String,
        current: f64,
        forward: bool,
    ) -> Result<JsValue, JsValue> {
        self.page
            .next_view_point_index(&self.id, source_id, series_id, current, forward)
    }

    pub async fn pick_data(
        &mut self,
        x: f32,
        y: f32,
        max_distance_px: f32,
    ) -> Result<JsValue, JsValue> {
        super::page_chart_steps::pick(&mut self.page, &self.id, x, y, max_distance_px, true).await
    }

    pub fn set_picked_data(&mut self, picked: JsValue) -> Result<(), JsValue> {
        self.page.set_picked_data(&self.id, picked)
    }

    pub fn on_press(&mut self, x: f32, y: f32) -> Result<bool, JsValue> {
        self.page.on_press(&self.id, x, y)
    }

    pub fn on_move(&mut self, dx: f32, dy: f32) -> Result<(), JsValue> {
        self.page.on_move(&self.id, dx, dy)
    }

    pub fn set_snap_modifier(&mut self, held: bool) -> Result<(), JsValue> {
        self.page.set_snap_modifier(&self.id, held)
    }

    pub fn on_release(&mut self) -> Result<(), JsValue> {
        self.page.on_release(&self.id)
    }

    pub fn clear_selection(&mut self) -> Result<(), JsValue> {
        self.page.clear_selection(&self.id)
    }

    pub fn has_selection(&mut self) -> Result<bool, JsValue> {
        self.page.has_selection(&self.id)
    }

    pub fn configure_streaming(&mut self, limits: JsValue) -> Result<(), JsValue> {
        self.page.configure_streaming(limits)
    }

    pub fn configure_auto_residency(
        &mut self,
        memory_budget_bytes: f64,
        working_set_limit_bytes: f64,
    ) -> Result<(), JsValue> {
        self.page
            .configure_auto_residency(memory_budget_bytes, working_set_limit_bytes)
    }

    pub fn request_auto_streaming_chart(
        &mut self,
        max_primitives_per_chunk: f64,
    ) -> Result<AutoStreamingRequestResult, JsValue> {
        self.page
            .request_auto_streaming_chart(&self.id, max_primitives_per_chunk)
    }

    pub fn auto_stream_chart_step(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.page
            .auto_stream_chart_step(&self.id, ids, revisions, sources)
    }

    pub fn register_streaming_column_sources(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
    ) -> Result<(), JsValue> {
        self.page
            .register_streaming_column_sources(&self.id, ids, revisions, lengths, encodings)
    }

    pub fn replace_streaming_column_sources(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
    ) -> Result<(), JsValue> {
        self.page
            .replace_streaming_column_sources(&self.id, ids, revisions, lengths, encodings)
    }

    pub fn request_resident_stream_handoff(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        lengths: Vec<f64>,
        encodings: Vec<String>,
        max_primitives_per_chunk: f64,
    ) -> Result<AutoStreamingRequestResult, JsValue> {
        self.page.request_resident_stream_handoff(
            &self.id,
            ids,
            revisions,
            lengths,
            encodings,
            max_primitives_per_chunk,
        )
    }

    pub fn auto_stream_chart_request_ranges(
        &mut self,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.page.auto_stream_chart_request_ranges(&self.id)
    }

    pub fn stream_selection_request_ranges(
        &mut self,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.page.stream_selection_request_ranges(&self.id)
    }

    pub fn stream_selection_submit_ranges(
        &mut self,
        request: &AutoStreamingRangeRequestResult,
        ids: Vec<String>,
        revisions: Vec<f64>,
        source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.page.stream_selection_submit_ranges(
            &self.id,
            request,
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    pub fn discard_stream_selection_request(
        &mut self,
        request: &AutoStreamingRangeRequestResult,
    ) -> Result<(), JsValue> {
        self.page.discard_stream_selection_request(request)
    }

    pub fn suspend_stream_selection(&mut self) -> Result<(), JsValue> {
        self.page.suspend_stream_selection(&self.id)
    }

    pub fn auto_stream_chart_submit_ranges(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.page.auto_stream_chart_submit_ranges(
            &self.id,
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    pub fn interrupt_render(&mut self) -> Result<String, JsValue> {
        self.page.interrupt_render(&self.id)
    }

    pub fn register_streaming_columns(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.page
            .register_streaming_columns(&self.id, ids, revisions, sources)
    }

    pub fn replace_streaming_columns(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.page
            .replace_streaming_columns(&self.id, ids, revisions, sources)
    }

    pub fn demote_auto_resident_columns(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<(), JsValue> {
        self.page
            .demote_auto_resident_columns(&self.id, ids, revisions, sources)
    }

    pub fn begin_streaming(&mut self, max_primitives_per_chunk: f64) -> Result<(), JsValue> {
        self.page
            .begin_streaming(&self.id, max_primitives_per_chunk)
    }

    pub fn stream_step(
        &mut self,
        ids: Vec<String>,
        revisions: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.page.stream_step(&self.id, ids, revisions, sources)
    }

    pub fn cancel_streaming(&mut self) -> Result<(), JsValue> {
        self.page.cancel_streaming(&self.id)
    }

    pub async fn cancel_streaming_and_wait(&mut self) -> Result<(), JsValue> {
        self.page.cancel_streaming_and_wait(self.id.clone()).await
    }

    pub fn set_stream_chunk_budget(&mut self, primitives: f64) -> Result<(), JsValue> {
        self.page.set_stream_chunk_budget(&self.id, primitives)
    }

    pub fn streaming_gpu_ready(&mut self) -> js_sys::Promise {
        self.page.streaming_gpu_ready()
    }

    pub fn stream_status(&mut self) -> Result<String, JsValue> {
        self.page.stream_status(&self.id)
    }

    pub fn inspect_column_admission(&mut self, lengths: Vec<f64>) -> Result<String, JsValue> {
        self.page.inspect_column_admission(lengths)
    }

    pub fn streaming_capabilities(&mut self) -> Result<String, JsValue> {
        self.page.streaming_capabilities(&self.id)
    }

    pub fn inspect_streaming_capabilities(
        &mut self,
        config_json: &str,
        series_json: &str,
    ) -> Result<String, JsValue> {
        self.page
            .inspect_streaming_capabilities(config_json, series_json)
    }

    pub fn request_stream_auto_fit(&mut self, padding: f64) -> Result<bool, JsValue> {
        self.page.request_stream_auto_fit(&self.id, padding)
    }

    pub fn streaming_usage(&mut self) -> StreamingUsageResult {
        self.page.streaming_usage()
    }

    pub fn stream_operation_request_ranges(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<AutoStreamingRangeRequestResult, JsValue> {
        self.page.stream_operation_request_ranges(&self.id, handle)
    }

    pub fn set_stream_operation_chunk_budget(
        &mut self,
        handle: &StreamingOperationHandle,
        max_primitives: f64,
    ) -> Result<(), JsValue> {
        self.page
            .set_stream_operation_chunk_budget(&self.id, handle, max_primitives)
    }

    pub fn stream_operation_submit_ranges(
        &mut self,
        handle: &StreamingOperationHandle,
        ids: Vec<String>,
        revisions: Vec<f64>,
        source_lengths: Vec<f64>,
        offsets: Vec<f64>,
        sources: js_sys::Array,
    ) -> Result<StreamingStepResult, JsValue> {
        self.page.stream_operation_submit_ranges(
            &self.id,
            handle,
            ids,
            revisions,
            source_lengths,
            offsets,
            sources,
        )
    }

    pub async fn cancel_stream_operation_and_wait(
        &mut self,
        handle: &StreamingOperationHandle,
    ) -> Result<(), JsValue> {
        self.page.cancel_stream_operation_and_wait(handle).await
    }
}

//! `FiggyChart` construction, shader sets, fonts and GPU memory.

use super::*;

/// The page-level calls of this file (#722): they read and write the
/// renderer only, never a chart's state.
pub(in crate::web) trait LifecyclePage {
    fn web_shader_set(&self) -> String;
    fn web_require_shader_set(&mut self, shaders: JsValue) -> Result<(), JsValue>;
    fn web_register_font(&mut self, bytes: &[u8]) -> Result<Vec<String>, JsValue>;
    fn web_set_pool_auto_growth(&mut self, enabled: bool);
    fn web_gpu_memory_status(&self) -> Result<JsValue, JsValue>;
}

impl LifecyclePage for WindowedRenderer<'static> {
    fn web_shader_set(&self) -> String {
        shader_set_name(self.shader_set()).into()
    }

    fn web_require_shader_set(&mut self, shaders: JsValue) -> Result<(), JsValue> {
        let set = shader_set_from_name(&shaders)?;
        self.require_shader_set(set);
        Ok(())
    }

    fn web_register_font(&mut self, bytes: &[u8]) -> Result<Vec<String>, JsValue> {
        let families = renderer::register_font_bytes(bytes.to_vec()).map_err(js_err)?;
        // Text may already be on screen in the fallback font — force a
        // decoration re-raster so the registration is visible.
        Ok(families)
    }

    fn web_set_pool_auto_growth(&mut self, enabled: bool) {
        self.set_pool_growth_policy(if enabled {
            GrowthPolicy::OnAllocFailure
        } else {
            GrowthPolicy::Fixed
        });
    }

    fn web_gpu_memory_status(&self) -> Result<JsValue, JsValue> {
        let usage = self.gpu_memory_usage();
        let pool = self.pool();
        let mut sources: Vec<_> = self
            .logical_column_ids()
            .filter_map(|id| {
                let column = self.logical_column(id)?;
                let (residency, encoded_bytes) = match column {
                    renderer::LogicalColumn::Resident(slot) => ("resident", Some(slot.byte_size)),
                    renderer::LogicalColumn::Streamed(_) => ("streamed", None),
                };
                Some(serde_json::json!({
                    "id": id,
                    "length": column.len(),
                    "revision": self.column_revision(id).map(|r| r.to_string()),
                    "residency": residency,
                    "encoded_bytes": encoded_bytes,
                }))
            })
            .collect();
        sources.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        let resources: Vec<_> = GpuResourceKind::ALL
            .iter()
            .copied()
            .map(|kind| {
                serde_json::json!({
                    "kind": kind.label(),
                    "live_bytes": usage.live_bytes_of(kind),
                    "retired_bytes": usage.retired_bytes_of(kind),
                })
            })
            .collect();
        let status = serde_json::json!({
            "total_bytes": usage.total_bytes(),
            "live_bytes": usage.live_bytes(),
            "retired_bytes": usage.retired_bytes(),
            "memory_budget_bytes": self.memory_budget(),
            "pool": {
                "capacity_bytes": pool.capacity(),
                "used_bytes": pool.used_bytes(),
                "free_bytes": pool.free_bytes(),
                "largest_free_bytes": pool.largest_free_region(),
                "backup_bytes": pool.backup_bytes(),
                "retired_bytes": usage.retired_bytes_of(renderer::GpuResourceKind::ColumnPool),
                "auto_growth": pool.growth_policy == GrowthPolicy::OnAllocFailure,
            },
            "resources": resources,
            "sources": sources,
        });
        to_js(&status)
    }
}
